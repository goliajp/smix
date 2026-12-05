import Darwin
import Foundation
import ObjectiveC.runtime
import SmixRunnerCore

extension EventRecorder {

  // Build a RecordedEvent with kind / selectorHints / frame / elementType /
  // location all best-effort filled via:
  //   1. `XCTStringFromAXNotification(code)` → notif name → `kind` classify
  //   2. `XCGetWrappedAXUIElementFromNotificationPayload(payload)` →
  //      XCAccessibilityElement wrapper (binary `_NSInlineData` decoded)
  //   3. Introspection on XCAccessibilityElement (or the directly-passed
  //      `element` param) for the 5 selector hint keys + frame + elementType
  // All steps fail-safe: dlsym miss / selector miss → the field stays nil,
  // the wire shape is preserved, and the host IR layer's fallback path
  // handles partially-filled events.
  static func makeEvent(code: Int, element: Any?, payload: Any?, appBundleId: String?) -> RecordedEvent {
    let ts = Int64(Date().timeIntervalSince1970 * 1000)
    var className: String?
    var description: String?

    // Decode notification name + classify kind. The decoded name is also
    // attached to payloadDescription for host-side visibility / debug.
    let notifName = decodeNotificationName(code: Int32(code))
    let kind = classifyKind(notificationName: notifName)

    // Resolve introspect target: prefer the directly-passed `element`
    // (3-arg swizzle gives it as XCAccessibilityElement); fall back to
    // wrapping the binary payload via `XCGet...FromNotificationPayload`.
    var introspectTarget: AnyObject?
    if let element = element as AnyObject? {
      introspectTarget = element
    } else if let payload = payload as AnyObject? {
      introspectTarget = wrapPayloadAsElement(payload: payload)
    }

    // The payload is an `_NSInlineData` (a private NSData subclass) whose
    // bytes start with `0x62706c69 73743030` = ASCII "bplist00": Apple
    // serializes the attribute dict as a binary plist. That means it can be
    // decoded with `NSPropertyListSerialization` directly — no CF API and no
    // async round trip to XCAXClient is required.
    let payloadDict: [String: Any]? = decodePayloadPlist(payload: payload, code: code)

    // Hints / frame / elementType extraction:
    //  1. Prefer payloadDict (plist-decoded attribute dict — Apple's
    //     own internal representation).
    //  2. Fall back to ObjC method invocation on the wrapped
    //     XCAccessibilityElement (frame works via `responds(to:)` + a direct
    //     IMP call; identifier / label etc miss the selector probe).
    let hints = payloadDict.flatMap(extractHintsFromDict)
      ?? introspectTarget.flatMap(extractHintsFromElement)
    let frame = payloadDict.flatMap(extractFrameFromDict)
      ?? introspectTarget.flatMap(extractFrameFromElement)
    let elementType = payloadDict.flatMap(extractElementTypeFromDict)
      ?? introspectTarget.flatMap(extractElementTypeFromElement)
    let location: Point? = {
      // For tap-like events, record the element's center as the action
      // location. The host may use it as a coordinate fallback if selector
      // resolution misses.
      guard kind == "tap", let f = frame else { return nil }
      return Point(x: f.x + f.width / 2.0, y: f.y + f.height / 2.0)
    }()

    if let payload = payload as AnyObject? {
      let cls = type(of: payload)
      className = NSStringFromClass(cls)
    } else if let element = element as AnyObject? {
      let cls = type(of: element)
      className = NSStringFromClass(cls)
    }

    // Truncated debug description — payloadClassName + notif name + raw
    // payload `description`. Useful for the host IR layer's fallback path
    // when hints / frame all came back nil.
    var descParts: [String] = []
    if let notifName { descParts.append("notif=\(notifName)") }
    if let payload = payload as AnyObject? {
      let raw = String(describing: payload)
      descParts.append("payload=\(raw.count > 256 ? String(raw.prefix(256)) + "…" : raw)")
    }
    if let element = element as AnyObject? {
      let raw = String(describing: element)
      descParts.append("element=\(raw.count > 256 ? String(raw.prefix(256)) + "…" : raw)")
    }
    if !descParts.isEmpty {
      description = descParts.joined(separator: " | ")
    }

    return RecordedEvent(
      timestampMs: ts,
      rawCode: code,
      kind: kind,
      location: location,
      endLocation: nil,
      durationMs: nil,
      text: nil,
      selectorHints: hints,
      elementType: elementType,
      frame: frame,
      appBundleId: appBundleId,
      payloadClassName: className,
      payloadDescription: description
    )
  }

  // MARK: - dlsym shims for XCTAutomationSupport C functions

  // RTLD_DEFAULT sentinel — same pattern as SmixIndigoHID/IOHIDDigitizerTap
  // (`UnsafeMutableRawPointer(bitPattern: -2)!`). XCTAutomationSupport is
  // already loaded in the runner process (XCUITest framework dependency),
  // so dlsym via the global sentinel finds the symbols without an explicit
  // dlopen.
  private static let rtldDefault: UnsafeMutableRawPointer = UnsafeMutableRawPointer(bitPattern: -2)!

  // Lazy one-time dlsym lookup. nil = symbol not present (older Xcode /
  // future SDK rename) → makeEvent skips kind / element wrap gracefully.
  //
  // Mach-O ABI artifact: C function symbols in `nm` output carry a leading
  // underscore (e.g. `_XCTStringFromAXNotification`), but `dlsym(...)`
  // expects the API name WITHOUT the underscore — dyld strips it internally
  // before lookup. Passing the underscore-prefixed name returns NULL
  // ("symbol not found"), which silently degrades kind classification to nil
  // for every event.
  private static let stringFromAXNotificationPtr: UnsafeMutableRawPointer? = {
    let p = dlsym(rtldDefault, "XCTStringFromAXNotification")
    if p == nil {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: dlsym XCTStringFromAXNotification miss\n".utf8))
    }
    return p
  }()

  private static let wrappedAXElementFromPayloadPtr: UnsafeMutableRawPointer? = {
    let p = dlsym(rtldDefault, "XCGetWrappedAXUIElementFromNotificationPayload")
    if p == nil {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: dlsym XCGetWrappedAXUIElementFromNotificationPayload miss\n".utf8))
    }
    return p
  }()

  static func decodeNotificationName(code: Int32) -> String? {
    guard let ptr = stringFromAXNotificationPtr else { return nil }
    typealias Fn = @convention(c) (Int32) -> Unmanaged<NSString>?
    let fn = unsafeBitCast(ptr, to: Fn.self)
    guard let unmanaged = fn(code) else { return nil }
    let name = unmanaged.takeUnretainedValue() as String
    // Log unique code→name pairs so we can see which notifications Apple's
    // runtime is firing. Single dump per code.
    dumpCodeNameOnce(code: Int(code), name: name)
    return name
  }

  private static var codeNameDumped: Set<Int> = []
  private static let codeNameDumpLock = NSLock()
  private static func dumpCodeNameOnce(code: Int, name: String) {
    codeNameDumpLock.lock()
    let already = codeNameDumped.contains(code)
    codeNameDumped.insert(code)
    codeNameDumpLock.unlock()
    if already { return }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: code=\(code) → name=\(name)\n".utf8))
  }

  private static func wrapPayloadAsElement(payload: AnyObject) -> AnyObject? {
    guard let ptr = wrappedAXElementFromPayloadPtr else { return nil }
    typealias Fn = @convention(c) (AnyObject) -> Unmanaged<AnyObject>?
    let fn = unsafeBitCast(ptr, to: Fn.self)
    guard let unmanaged = fn(payload) else { return nil }
    return unmanaged.takeUnretainedValue()
  }

  // MARK: - kind classification

  // Apple notification name → smix event kind. The known names are read off
  // the live runtime via the stderr dump above; unknown names map to nil so
  // the host IR's fallback (payloadDescription-based selector) kicks in.
  private static func classifyKind(notificationName name: String?) -> String? {
    guard let name else { return nil }
    let lower = name.lowercased()
    if lower.contains("hidevent") { return "tap" }
    if lower.contains("firstresponder") { return "focus" }
    if lower.contains("usertesting") { return "snapshot" }
    if lower.contains("orientation") { return "orientation" }
    return nil
  }

  // MARK: - KVC introspect on XCAccessibilityElement

  // 5-field OR-match. XCAccessibilityElement is NOT KVC-compliant —
  // `valueForKey:identifier` throws an NSUnknownKey exception on the live
  // class. Instead, probe via `responds(to:)` + `perform(_:)` per selector:
  // Apple's private ObjC class only exposes specific selectors, not generic
  // KVC. The first-call dump (see `dumpElementMethodsOnce`) lists every
  // instance method so the candidate selector names below can be adjusted
  // against whatever the running OS actually exposes. The probe tries each
  // candidate via `responds(to:)` and returns the first hit.
  private static func extractHintsFromElement(_ element: AnyObject) -> SelectorHints? {
    dumpElementMethodsOnce(element)
    let id = stringValueViaSelector(element,
      ["identifier", "accessibilityIdentifier", "_axIdentifier", "axIdentifier"])
    let lbl = stringValueViaSelector(element,
      ["label", "accessibilityLabel", "_axLabel", "axLabel"])
    let title = stringValueViaSelector(element,
      ["title", "accessibilityTitle", "_axTitle"])
    let ph = stringValueViaSelector(element,
      ["placeholderValue", "accessibilityPlaceholderValue", "_axPlaceholderValue"])
    let val = stringValueViaSelector(element,
      ["value", "accessibilityValue", "stringValue", "_axValue"])
    if id == nil && lbl == nil && title == nil && ph == nil && val == nil {
      return nil
    }
    return SelectorHints(
      identifier: id,
      label: lbl,
      title: title,
      placeholderValue: ph,
      valueString: val
    )
  }

  private static func extractFrameFromElement(_ element: AnyObject) -> Rect? {
    guard let ns = element as? NSObject else { return nil }
    for name in ["frame", "axFrame", "accessibilityFrame", "_frame"] {
      let sel = NSSelectorFromString(name)
      guard ns.responds(to: sel) else { continue }
      // CGRect returns require manual decode via NSInvocation or
      // NSMethodSignature — perform(_:) returns Unmanaged<AnyObject>
      // which can't hold a CGRect (struct return). Use a manual ObjC-
      // style typed shim via method_getImplementation + unsafeBitCast.
      guard let method = class_getInstanceMethod(type(of: ns), sel) else { continue }
      let imp = method_getImplementation(method)
      typealias Fn = @convention(c) (NSObject, Selector) -> CGRect
      let fn = unsafeBitCast(imp, to: Fn.self)
      let rect = fn(ns, sel)
      // Sanity: zero-frame events are common (focus-only notif) — return
      // them rather than discarding so the host still sees the field.
      return Rect(
        x: Double(rect.origin.x), y: Double(rect.origin.y),
        width: Double(rect.size.width), height: Double(rect.size.height)
      )
    }
    return nil
  }

  private static func extractElementTypeFromElement(_ element: AnyObject) -> Int? {
    guard let ns = element as? NSObject else { return nil }
    for name in ["elementType", "axElementType", "type"] {
      let sel = NSSelectorFromString(name)
      guard ns.responds(to: sel) else { continue }
      guard let method = class_getInstanceMethod(type(of: ns), sel) else { continue }
      let imp = method_getImplementation(method)
      // elementType is `unsigned long long` (XCUIElementType raw) — match
      // ObjC `unsigned long` (NSUInteger). Use UInt64 to be safe across
      // both 32/64-bit ABI on simulator.
      typealias Fn = @convention(c) (NSObject, Selector) -> UInt64
      let fn = unsafeBitCast(imp, to: Fn.self)
      let raw = fn(ns, sel)
      return Int(raw)
    }
    return nil
  }

  private static func stringValueViaSelector(_ element: AnyObject, _ candidates: [String]) -> String? {
    guard let ns = element as? NSObject else { return nil }
    for name in candidates {
      let sel = NSSelectorFromString(name)
      guard ns.responds(to: sel) else { continue }
      guard let unmanaged = ns.perform(sel) else { continue }
      // perform(_:) returns Unmanaged<AnyObject>; take and cast to NSString.
      let any = unmanaged.takeUnretainedValue()
      if let str = any as? String {
        return str.isEmpty ? nil : str
      }
    }
    return nil
  }

  // MARK: - payload binary plist decode

  // Payload shape, from the outside in:
  //  1. The payload is `_NSInlineData`, a private NSData subclass.
  //  2. Its bytes start with the `bplist00` magic — binary plist format.
  //  3. `PropertyListSerialization.propertyList(...)` parses it, but the
  //     top-level dict is `{$archiver, $objects, $top, $version}` — an
  //     NSKeyedArchiver envelope, NOT a flat attribute dict.
  //  4. NSKeyedUnarchiver walks the $objects table and reconstructs the real
  //     Apple object graph. The root is typically an NSDictionary keyed by
  //     Apple's internal attribute keys (`identifier` / `label` / `value` /
  //     `frame` / `elementType` etc).
  private static func decodePayloadPlist(payload: Any?, code: Int) -> [String: Any]? {
    guard let data = payload as? Data else { return nil }
    // Try NSKeyedUnarchiver first (the observed envelope). Allow any
    // class — the payload may carry XCAccessibilityElement / NSDictionary
    // / NSValue / private Apple classes. `secureCoding` opt-in is off
    // because we don't pre-know the class graph; dev-time tool only.
    if let unarchiver = try? NSKeyedUnarchiver(forReadingFrom: data) {
      unarchiver.requiresSecureCoding = false
      if let root = unarchiver.decodeObject(forKey: NSKeyedArchiveRootObjectKey) {
        let dict = normalizeToStringKeyedDict(root)
        dumpPayloadDictByCode(dict, code: code)
        return dict
      }
    }
    // Fall back to raw plist parse (in case payload is a non-archived dict).
    if let parsed = try? PropertyListSerialization.propertyList(
      from: data, options: [], format: nil
    ) {
      let dict = normalizeToStringKeyedDict(parsed)
      dumpPayloadDictByCode(dict, code: code)
      return dict
    }
    return nil
  }

  private static func normalizeToStringKeyedDict(_ value: Any) -> [String: Any]? {
    if let d = value as? [String: Any] { return d }
    if let d = value as? [AnyHashable: Any] {
      return Dictionary(uniqueKeysWithValues: d.compactMap {
        (k, v) -> (String, Any)? in ("\(k)", v)
      })
    }
    // Some payloads root at an array containing one dict (e.g. tap event
    // delivers `[[String:Any]]`); peel one level if homogeneous.
    if let arr = value as? [Any], let first = arr.first as? [String: Any] {
      return first
    }
    return nil
  }

  // Dump the decoded payload plist dict's keys once per notification code.
  // Different notification codes carry different payload dict shapes, so a
  // single-shot dump would miss the variation.
  private static var payloadDumpedCodes: Set<Int> = []
  private static let payloadDumpLock = NSLock()
  private static func dumpPayloadDictByCode(_ dict: [String: Any]?, code: Int) {
    payloadDumpLock.lock()
    let already = payloadDumpedCodes.contains(code)
    if dict != nil { payloadDumpedCodes.insert(code) }
    payloadDumpLock.unlock()
    if already { return }
    guard let dict else { return }
    let keys = dict.keys.sorted()
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: payload dict for code=\(code) (count=\(keys.count)):\n".utf8))
    for k in keys {
      let v = dict[k]
      let preview = String(describing: v ?? "nil").prefix(120)
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder:   [code=\(code)] \(k) :: \(preview)\n".utf8))
    }
  }

  private static func extractHintsFromDict(_ dict: [String: Any]) -> SelectorHints? {
    let id = stringFromDict(dict, candidates: [
      "identifier", "axIdentifier", "_XCElementIdentifier", "XCElementIdentifier",
      "XCAttributeIdentifier", "AXIdentifier",
    ])
    let lbl = stringFromDict(dict, candidates: [
      "label", "axLabel", "XCElementLabel", "AXLabel", "_XCElementLabel",
    ])
    let title = stringFromDict(dict, candidates: [
      "title", "axTitle", "AXTitle",
    ])
    let ph = stringFromDict(dict, candidates: [
      "placeholderValue", "axPlaceholderValue", "AXPlaceholderValue",
    ])
    let val = stringFromDict(dict, candidates: [
      "value", "axValue", "stringValue", "AXValue",
    ])
    if id == nil && lbl == nil && title == nil && ph == nil && val == nil {
      return nil
    }
    return SelectorHints(
      identifier: id, label: lbl, title: title,
      placeholderValue: ph, valueString: val
    )
  }

  private static func extractFrameFromDict(_ dict: [String: Any]) -> Rect? {
    for key in ["frame", "axFrame", "XCElementFrame", "AXFrame"] {
      guard let raw = dict[key] else { continue }
      // Could be NSValue-wrapped CGRect, or a [String:Double] dict, or
      // an array of 4 numbers — try each.
      if let nsValue = raw as? NSValue {
        let r = nsValue.cgRectValue
        return Rect(
          x: Double(r.origin.x), y: Double(r.origin.y),
          width: Double(r.size.width), height: Double(r.size.height)
        )
      }
      if let coords = raw as? [String: Double] {
        return Rect(
          x: coords["X"] ?? coords["x"] ?? 0,
          y: coords["Y"] ?? coords["y"] ?? 0,
          width: coords["Width"] ?? coords["width"] ?? 0,
          height: coords["Height"] ?? coords["height"] ?? 0
        )
      }
      if let arr = raw as? [Double], arr.count == 4 {
        return Rect(x: arr[0], y: arr[1], width: arr[2], height: arr[3])
      }
    }
    return nil
  }

  private static func extractElementTypeFromDict(_ dict: [String: Any]) -> Int? {
    for key in ["elementType", "axElementType", "XCElementType", "AXElementType"] {
      if let raw = dict[key] as? Int {
        return raw
      }
      if let raw = dict[key] as? NSNumber {
        return raw.intValue
      }
    }
    return nil
  }

  private static func stringFromDict(_ dict: [String: Any], candidates: [String]) -> String? {
    for key in candidates {
      if let s = dict[key] as? String, !s.isEmpty {
        return s
      }
    }
    return nil
  }

  // One-time dump of XCAccessibilityElement (or whatever class the wrapped
  // element resolves to) instance methods. Helps narrow the candidate
  // selector list above to what the running OS really exposes.
  private static var elementDumpOnce: Bool = false
  private static let elementDumpLock = NSLock()
  private static func dumpElementMethodsOnce(_ element: AnyObject) {
    elementDumpLock.lock()
    let already = elementDumpOnce
    elementDumpOnce = true
    elementDumpLock.unlock()
    if already { return }
    let cls: AnyClass = type(of: element)
    dumpInstanceMethods(of: cls, label: "Element(\(NSStringFromClass(cls)))")
    if let superCls = class_getSuperclass(cls) {
      dumpInstanceMethods(of: superCls, label: "Element-super(\(NSStringFromClass(superCls)))")
    }
  }

}

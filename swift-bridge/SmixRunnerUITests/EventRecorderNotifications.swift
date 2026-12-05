import Foundation
import ObjectiveC.runtime

extension EventRecorder {
  // Sweep code 1..9999 through XCTStringFromAXNotification to dump every
  // named notification known to XCTAutomationSupport. Helps
  // identify the HIDEvent / element-bearing notification codes Apple
  // exposes (not just the ones the framework happens to fire on startup).
  // One-shot; runs once per installSwizzle().
  static func sweepNotificationNames() {
    var lines: [String] = []
    for code in 1...9999 {
      if let name = decodeNotificationName(code: Int32(code)) {
        // decodeNotificationName already calls dumpCodeNameOnce internally
        // for codes seen at runtime, but sweep covers codes never fired.
        // Filter out the `"AXNotification <N>"` fallback (= unnamed).
        if !name.hasPrefix("AXNotification ") {
          lines.append("\(code) → \(name)")
        }
      }
    }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: sweep found \(lines.count) named AX notifications\n".utf8))
    for line in lines {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: sweep  \(line)\n".utf8))
    }
  }

  // Actively subscribe to UI-element-bearing notifications by calling
  // `_registerForAXNotification:error:` for every named code the
  // sweep finds. Apple's XCAXClient_iOS only auto-registers framework
  // lifecycle notifications (PidStatusChanged / AppAccessibilityReady /
  // UserTesting); HIDEvent / FirstResponderChanged / element-attribute
  // notifications require explicit registration to be delivered to
  // `handleAccessibilityNotification:fromElement:payload:`.
  static func registerForUIEventNotifications(target: AnyClass) {
    // XCAXClient_iOS has no class methods (meta-class dump confirmed) and
    // no obvious singleton accessor. maestro grabs the instance via
    // `XCUIDevice.sharedDevice.accessibilityInterface` (AXClientProxy.m).
    // We mirror that path: XCUIDevice is a public XCUITest class; the
    // `accessibilityInterface` property is private but accessible via
    // KVC / perform.
    guard let uiDeviceClass = NSClassFromString("XCUIDevice") else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: XCUIDevice not found, cannot register\n".utf8))
      return
    }
    let sharedDeviceSel = NSSelectorFromString("sharedDevice")
    guard let sharedDeviceMethod = class_getClassMethod(uiDeviceClass, sharedDeviceSel) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: XCUIDevice +sharedDevice class method not found\n".utf8))
      return
    }
    let sharedImp = method_getImplementation(sharedDeviceMethod)
    typealias SharedFn = @convention(c) (AnyClass, Selector) -> NSObject
    let sharedFn = unsafeBitCast(sharedImp, to: SharedFn.self)
    let sharedDevice = sharedFn(uiDeviceClass, sharedDeviceSel)

    // Get the `accessibilityInterface` instance property → XCAXClient_iOS.
    let axInterfaceSel = NSSelectorFromString("accessibilityInterface")
    guard sharedDevice.responds(to: axInterfaceSel),
          let unmanaged = sharedDevice.perform(axInterfaceSel) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: XCUIDevice.sharedDevice.accessibilityInterface not accessible\n".utf8))
      return
    }
    guard let clientInstance = unmanaged.takeUnretainedValue() as? NSObject else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: accessibilityInterface returned unexpected type\n".utf8))
      return
    }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: got XCAXClient_iOS via XCUIDevice.sharedDevice.accessibilityInterface → \(NSStringFromClass(type(of: clientInstance)))\n".utf8))

    // Register: `BOOL _registerForAXNotification:(int)code error:(NSError**)`
    let regSel = NSSelectorFromString("_registerForAXNotification:error:")
    guard let regMethod = class_getInstanceMethod(target, regSel) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: _registerForAXNotification:error: not found\n".utf8))
      return
    }
    let regImp = method_getImplementation(regMethod)
    typealias RegFn = @convention(c) (NSObject, Selector, Int32, UnsafeMutablePointer<NSError?>?) -> Bool
    let regFn = unsafeBitCast(regImp, to: RegFn.self)

    var registered = 0
    var failed = 0
    for code in 1...9999 {
      guard let name = decodeNotificationName(code: Int32(code)),
            !name.hasPrefix("AXNotification ") else { continue }
      var err: NSError?
      let ok = withUnsafeMutablePointer(to: &err) { errPtr in
        regFn(clientInstance, regSel, Int32(code), errPtr)
      }
      if ok {
        registered += 1
        FileHandle.standardError.write(
          Data("smix-runner: EventRecorder: registered \(name) (code=\(code))\n".utf8))
      } else {
        failed += 1
        if failed <= 5 {
          FileHandle.standardError.write(
            Data("smix-runner: EventRecorder: register \(name) (code=\(code)) failed: \(String(describing: err))\n".utf8))
        }
      }
    }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: registered \(registered) AX notifications (failed=\(failed))\n".utf8))
  }

  // Class method list dump (sweep instance methods only finds
  // `-` methods, not `+`). Apple's singleton accessors are usually class
  // methods (`+sharedFoo`); they live on the meta-class.
  static func dumpClassMethods(of cls: AnyClass, label: String) {
    var count: UInt32 = 0
    guard let methodList = class_copyMethodList(cls, &count) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: \(label) has no class methods\n".utf8))
      return
    }
    defer { free(methodList) }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: \(label) class methods (count=\(count)):\n".utf8))
    let buf = UnsafeBufferPointer(start: methodList, count: Int(count))
    var lines: [String] = []
    for i in 0..<Int(count) {
      let sel = method_getName(buf[i])
      lines.append(NSStringFromSelector(sel))
    }
    lines.sort()
    for name in lines {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder:   \(label) :: +\(name)\n".utf8))
    }
  }

  // When `handleAccessibilityNotification:withPayload:` (as named in
  // maestro's copied XCAXClient_iOS.h) isn't found on the live class, dump
  // every registered instance method's selector + signature to stderr. This
  // is the cheapest path to identifying the actual selector name on the OS
  // we run against versus whatever iOS version that header dump came from.
  static func dumpInstanceMethods(of cls: AnyClass, label: String) {
    var count: UInt32 = 0
    guard let methodList = class_copyMethodList(cls, &count) else {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder: \(label) has no instance methods\n".utf8))
      return
    }
    defer { free(methodList) }
    FileHandle.standardError.write(
      Data("smix-runner: EventRecorder: \(label) instance methods (count=\(count)):\n".utf8))
    let buf = UnsafeBufferPointer(start: methodList, count: Int(count))
    var lines: [String] = []
    for i in 0..<Int(count) {
      let method = buf[i]
      let sel = method_getName(method)
      let name = NSStringFromSelector(sel)
      // Filter to selectors plausibly related to notifications / events /
      // handling, plus everything containing "notif" or "handle" anywhere
      // — keep the dump targeted but not so narrow we miss a renamed
      // form (e.g. `_didReceiveAccessibilityNotification:`).
      let lower = name.lowercased()
      if lower.contains("notif") || lower.contains("handle") ||
         lower.contains("event") || lower.contains("payload") ||
         lower.contains("ax") {
        lines.append(name)
      }
    }
    lines.sort()
    for name in lines {
      FileHandle.standardError.write(
        Data("smix-runner: EventRecorder:   \(label) :: \(name)\n".utf8))
    }
  }
}

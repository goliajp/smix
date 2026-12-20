import XCTest
import SmixRunnerCore

// Fast keyboard path via the XCTest private daemon proxy.
// `XCTRunnerDaemonSession.sharedSession.daemonProxy` exposes the
// `_XCT_sendString:maximumFrequency:completion:` selector, which submits a
// string to the on-device test daemon and types it into the currently
// focused element at the requested typing frequency. This is 10-100×
// faster than `XCUIElement.typeText` (which forces a separate XCUITest
// query + isHittable + per-char keyboard event roundtrip), because the
// daemon talks directly to the IOHIDEvent layer inside the sim.
//
// Cross-tool reference: maestro uses the same selector at
// `typingFrequency=10`; smix defaults to 200, since (a) the daemon
// throttles internally if events overflow, and (b) our flow is
// non-redactable QA scripting (`shouldRedact: false`). 200 was verified
// against a complex bench (3 iter × 30 step + login-tap +
// tap-text-selector) with no regression.
//
// This path patches no Apple binary and injects into no other process:
// the daemon proxy is XCTest's own private API, already loaded inside
// our test target.
private final class DaemonKeyboard: @unchecked Sendable {
  static let shared = DaemonKeyboard()
  private let proxy: NSObject?

  private init() {
    guard let clazz = NSClassFromString("XCTRunnerDaemonSession") else {
      self.proxy = nil; return
    }
    let sharedSel = NSSelectorFromString("sharedSession")
    let imp = clazz.method(for: sharedSel)
    typealias SharedFn = @convention(c) (AnyClass, Selector) -> NSObject
    let session = unsafeBitCast(imp, to: SharedFn.self)(clazz, sharedSel)
    self.proxy = session.perform(NSSelectorFromString("daemonProxy"))?
      .takeUnretainedValue() as? NSObject
  }

  /// Type `text` via the test daemon at up to `typingFrequency` chars/sec.
  /// Throws on missing proxy / daemon error.
  func sendString(_ text: String, typingFrequency: Int = 100) async throws {
    guard let proxy = self.proxy else {
      throw NSError(
        domain: "DaemonKeyboard", code: 1,
        userInfo: [NSLocalizedDescriptionKey: "XCTRunnerDaemonSession daemonProxy unavailable"])
    }
    let selector = NSSelectorFromString("_XCT_sendString:maximumFrequency:completion:")
    let imp = proxy.method(for: selector)
    typealias Method = @convention(c) (
      NSObject, Selector, NSString, Int, @escaping (Error?) -> Void
    ) -> Void
    let method = unsafeBitCast(imp, to: Method.self)
    return try await withCheckedThrowingContinuation { continuation in
      method(proxy, selector, text as NSString, typingFrequency) { error in
        if let error = error {
          continuation.resume(throwing: error)
        } else {
          continuation.resume(returning: ())
        }
      }
    }
  }
}

/// Look for the typable element `selectorText` names, focus it, and say where it was found and
/// what it was. A focus-tap can hit a vanished element, so the span is guarded; a look that was
/// caught found nothing. nil scope: the app's own tree; "all-windows": also behind a native modal.
func smixFocusNamedField(
  on app: XCUIApplication, selectorText: String, scope: String?, span: String
) -> FillTargetPolicy.Found {
  smixGuarded(span) { () -> FillTargetPolicy.Found in
    let predicate = smixTypablePredicate(for: .text(selectorText))
    let element = app.descendants(matching: .any).matching(predicate).firstMatch
    if element.exists { return smixActivated(element, app, span: span, FillTargetPolicy.Found.inApp) }
    if scope == "all-windows",
       let m = firstSeeThroughMatch(app: app, selector: .text(selectorText)) {
      return smixActivated(m, app, span: span, FillTargetPolicy.Found.behindAModal)
    }
    return .nowhere
  } ?? .nowhere
}

/// Read what `element` is from one snapshot of it, then focus it unless it
/// holds the focus; `notRead`, a runner log line, and nothing focused when
/// the snapshot failed.
private func smixActivated(
  _ element: XCUIElement, _ app: XCUIApplication, span: String,
  _ place: (FillTargetPolicy.Activated) -> FillTargetPolicy.Found
) -> FillTargetPolicy.Found {
  let snap: XCUIElementSnapshot
  do { snap = try element.snapshot() } catch {
    FileHandle.standardError.write(
      Data("smix-runner: \(span) matched field not read: \(error.localizedDescription)\n".utf8))
    return .notRead(error.localizedDescription)
  }
  let activated = FillTargetPolicy.Activated(
    identifier: snap.identifier, label: snap.label, frame: smixRect(snap.frame),
    appFrame: smixRect(smixAppFrame(app)))
  if !element.hasFocus { smixActivate(element) }
  return place(activated)
}

func smixFill(
  on app: XCUIApplication, request: KeyboardRoute.FillRequest, scope: String?,
  dispatch: SmixRunnerServer.InputDispatchMode
) async -> SmixRunnerServer.KeyboardOutcome {
  let selectorText = request.selector.text
  let t0 = DispatchTime.now()
  // The form that names no field types where the focus is, so it first
  // needs evidence that something holds it: with nothing focused the
  // daemon send went ahead and answered ok, the field still empty.
  // `key-events` types into the focus without asking the tree for that
  // evidence: it is for fields the a11y tree cannot see. What counts as
  // evidence is in `FillFocusPolicy`; what is observed is here, because
  // only this side can look.
  let policyDispatch: FillFocusPolicy.Dispatch
  switch dispatch {
  case .keyEvents: policyDispatch = .keyEvents
  case .a11y: policyDispatch = .a11y
  }
  let begun = FillTargetPolicy.begin(request.ask, selectorText: selectorText, scope: scope) {
    smixFocusNamedField(on: app, selectorText: $0, scope: $1, span: "fill-focus")
  }
  let ask: FillSequence.Ask
  switch begun {
  case .focused(let a):
    ask = a
    // A field tapped a moment ago may not hold focus yet: on a hosted
    // simulator the first field after a cold launch had neither focus
    // nor a keyboard at the one look this used to take. Evidence at the
    // first look proceeds on that look; without it the looks repeat
    // until one begun past the budget still finds nothing.
    let began = Date()
    var looks: [FocusArrival.Look] = []
    looking: while true {
      switch FillFocusPolicy.decide(
        dispatch: policyDispatch, isFocusedSelector: true,
        looks: looks, budget: FocusArrival.fillBudget)
      {
      case .proceed:
        break looking
      case .refuse(let saw):
        return .nothingFocused(saw: saw)
      case .keepLooking:
        if !looks.isEmpty { try? await Task.sleep(nanoseconds: 100_000_000) }
        let at = Date().timeIntervalSince(began)
        // A guard that caught reads as no evidence, deliberately:
        // "I could not look" and "there is nothing there" both mean
        // this fill cannot be reported as having landed.
        let evidence = smixGuarded("fill-focus-evidence") { () -> [Bool] in
          let focusedPred = NSPredicate(format: "hasKeyboardFocus == true")
          let anyFocused = app.descendants(matching: .any)
            .matching(focusedPred).firstMatch.exists
          return [anyFocused, app.keyboards.firstMatch.exists]
        } ?? [false, false]
        looks.append(FocusArrival.Look(at: at, focus: evidence[0], keyboard: evidence[1]))
      }
    }
  case .named(let own):
    ask = own
  // a named field not on screen is not found: nothing else is focused in its place
  case .notFound: return .notFound
  case .notRead(let saw): return .fieldNotRead(saw: saw)
  }
  let t1 = DispatchTime.now()
  let answer = await FillSequence.fill(
    ask, smixFillSteps(app, typingFrequency: request.typingFrequency))
  let daemonSendMs = SmixRunnerServer.msBetween(t1, DispatchTime.now())
  ClearLogWriter.shared.write(answer, route: .fill)
  return .answered(
    answer, focusMs: SmixRunnerServer.msBetween(t0, t1), daemonSendMs: daemonSendMs)
}

func smixClear(
  on app: XCUIApplication, request: KeyboardRoute.ClearRequest, scope: String?
) async -> SmixRunnerServer.KeyboardOutcome {
  let selectorText = request.selector.text
  let t0 = DispatchTime.now()
  let ask: FillSequence.Ask
  switch FillTargetPolicy.begin(request.ask, selectorText: selectorText, scope: scope, look: {
    smixFocusNamedField(on: app, selectorText: $0, scope: $1, span: "clear-focus")
  }) {
  case .focused(let a), .named(let a): ask = a
  case .notFound: return .notFound
  case .notRead(let saw): return .fieldNotRead(saw: saw)
  }
  let t1 = DispatchTime.now()
  let answer = await FillSequence.clear(ask, smixFillSteps(app, typingFrequency: 200))
  let daemonSendMs = SmixRunnerServer.msBetween(t1, DispatchTime.now())
  ClearLogWriter.shared.write(answer, route: .clear)
  return .answered(
    answer, focusMs: SmixRunnerServer.msBetween(t0, t1), daemonSendMs: daemonSendMs)
}

/// Numbers the fills and clears of this process and writes what each clear
/// read to the runner's log.
private final class ClearLogWriter: @unchecked Sendable {
  static let shared = ClearLogWriter()
  private let lock = NSLock()
  private var requests = 0

  func write(_ answer: FillSequence.Answer, route: FillSequence.Route) {
    lock.withLock {
      requests += 1
      for line in FillSequence.logLines(answer, route: route, request: requests) {
        FileHandle.standardError.write(Data((line + "\n").utf8))
      }
    }
  }
}

func smixPressKey(_ key: String) async -> SmixRunnerServer.KeyboardOutcome {
  let t0 = DispatchTime.now()
  #if os(tvOS)
  // A television has no keyboard to send keys to: each key is the
  // remote button that does the same — arrows move the focus,
  // return selects, escape goes back (Menu), space plays or pauses.
  let remote: [String: XCUIRemote.Button] = [
    "arrowUp": .up, "arrowDown": .down, "arrowLeft": .left, "arrowRight": .right,
    "return": .select, "escape": .menu, "back": .menu, "space": .playPause, "home": .home,
  ]
  guard let button = remote[key] else { return .notFound }
  XCUIRemote.shared.press(button)
  return .success(focusMs: 0, daemonSendMs: SmixRunnerServer.msBetween(t0, DispatchTime.now()))
  #endif
  // `home` is not a keyboard event: it goes through XCUIDevice.
  // lock / volumeUp / volumeDown never reach here — the route
  // refuses them by name first (KeyboardRoute.missingButton),
  // because this device has no button to press.
  switch key {
  case "home":
    XCUIDevice.shared.press(XCUIDevice.Button.home)
    let t2 = DispatchTime.now()
    return .success(focusMs: 0, daemonSendMs: SmixRunnerServer.msBetween(t0, t2))
  default: break
  }
  // text path (`_XCT_sendString`): the software keyboard's return / delete /
  // space. On an iPhone or iPad the route refuses tab, escape and the arrows
  // before here: a hardware key is the host's to press, and never through
  // `XCUIElement.typeKey` — it moves no focus and disconnects the hardware keyboard.
  let mapping: [String: String] = [
    "return": XCUIKeyboardKey.return.rawValue,
    "delete": XCUIKeyboardKey.delete.rawValue,
    "tab":    XCUIKeyboardKey.tab.rawValue,
    "space":  XCUIKeyboardKey.space.rawValue,
    "escape": XCUIKeyboardKey.escape.rawValue,
    "arrowUp":    XCUIKeyboardKey.upArrow.rawValue,
    "arrowDown":  XCUIKeyboardKey.downArrow.rawValue,
    "arrowLeft":  XCUIKeyboardKey.leftArrow.rawValue,
    "arrowRight": XCUIKeyboardKey.rightArrow.rawValue,
  ]
  guard let raw = mapping[key] else { return .notFound }
  let t1 = DispatchTime.now()
  do {
    try await DaemonKeyboard.shared.sendString(raw, typingFrequency: 200)
    let t2 = DispatchTime.now()
    return .success(
      focusMs: SmixRunnerServer.msBetween(t0, t1),
      daemonSendMs: SmixRunnerServer.msBetween(t1, t2)
    )
  } catch { return .notFound }
}

func smixInputText(
  on app: XCUIApplication, request: InputTextRoute.InputTextRequest
) async -> FillSequence.Answer {
  await FillSequence.type(request.ask, smixFillSteps(app, typingFrequency: 200))
}

/// What a fill does to the app, for `FillSequence`: read the focused field,
/// look where the focus is, send keys, wait.
func smixFillSteps(_ app: XCUIApplication, typingFrequency: Int) -> FillSequence.Steps {
  FillSequence.Steps(
    read: { smixReadFocusedField(app) },
    look: { tapped in await smixLookForFocus(app, tapped) },
    appFrame: { smixGuarded("fill-app-frame") { smixRect(smixAppFrame(app)) } ?? [] },
    tap: { p in _ = await smixTapAtCoordinate(
      on: app, nx: p[0], ny: p[1], times: 1, intervalMs: 0, holdMs: TouchTimeline.defaultHoldMs,
      doubleTap: false, aimedAt: nil, entryMs: Date().timeIntervalSince1970 * 1000) },
    retapLook: { smixRetapLook(app) },
    sendDeletes: { n in try await DaemonKeyboard.shared.sendString(
      String(repeating: XCUIKeyboardKey.delete.rawValue, count: n), typingFrequency: 200) },
    sendText: { try await DaemonKeyboard.shared.sendString($0, typingFrequency: typingFrequency) },
    sleep: { seconds in try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000)) },
    now: { ProcessInfo.processInfo.systemUptime })
}

/// `[x, y, width, height]`
private func smixRect(_ f: CGRect) -> [Double] { [f.origin.x, f.origin.y, f.size.width, f.size.height].map(Double.init) }

private func smixNotAString(_ value: Any?) -> Bool { value != nil && !(value is String) }

/// The attributes of a snapshot node, by its public properties.
func smixRawField(_ snap: XCUIElementSnapshot) -> TextLanded.RawField {
  let value = snap.value
  return TextLanded.RawField(
    typeNumber: snap.elementType.rawValue, identifier: snap.identifier, label: snap.label,
    frame: smixRect(snap.frame),
    value: value as? String, placeholder: snap.placeholderValue,
    valueNotString: smixNotAString(value))
}

/// The element holding the keyboard focus, read from its own snapshot.
private func smixFocusedRawField(_ app: XCUIApplication) -> FocusInTarget.FocusedRead {
  let focused = app.descendants(matching: .any)
    .matching(NSPredicate(format: "hasKeyboardFocus == true")).firstMatch
  guard focused.exists else { return .notFound }
  guard let snap = try? focused.snapshot() else { return .readFailed }
  return .read(smixRawField(snap))
}

/// Absent when no element holds the focus and when the one that does could not be read.
func smixReadFocusedField(_ app: XCUIApplication) -> TextLanded.Read {
  guard case .read(let raw)? = smixGuarded("fill-read", { smixFocusedRawField(app) }) else {
    return .absent
  }
  return TextLanded.Read.of(raw)
}

/// How `FocusInTarget` reads a node of the app's snapshot: the attributes by
/// the public properties of the cast, the focus and the children by key
/// (`children` by key gives every child, the property a curated subset).
let smixSnapshotReader = FocusInTarget.Reader(
  hasKeyboardFocus: { (($0 as? NSObject)?.value(forKey: "hasKeyboardFocus") as? Bool) == true },
  identifier: { ($0 as? XCUIElementSnapshot)?.identifier ?? "" },
  label: { ($0 as? XCUIElementSnapshot)?.label ?? "" },
  typeNumber: { ($0 as? XCUIElementSnapshot)?.elementType.rawValue ?? 1 },
  frame: { node in (node as? XCUIElementSnapshot).map { smixRect($0.frame) } ?? [0, 0, 0, 0] },
  children: { (($0 as? NSObject)?.value(forKey: "children") as? [AnyObject]) ?? [] },
  value: { ($0 as? XCUIElementSnapshot)?.value as? String },
  placeholder: { ($0 as? XCUIElementSnapshot)?.placeholderValue },
  casts: { $0 is XCUIElementSnapshot },
  valueNotString: { smixNotAString(($0 as? XCUIElementSnapshot)?.value) })

/// Where the keyboard focus is relative to what the host tapped. The app's
/// snapshot is read when the host sent a name and an element holds the focus.
/// Each look says on the runner's log what it took and saw, or that it was not made.
func smixLookForFocus(_ app: XCUIApplication, _ tapped: FocusInTarget.Tapped) async
  -> FocusInTarget.Look
{
  // a snapshot of an app in the background waits 30 s for its window
  let inFront = await SmixRunnerServer.onMain { app.state == .runningForeground }
  var look = FocusInTarget.notMade(.appNotInFront)
  let t0 = DispatchTime.now()
  var snapMs: UInt32?
  if inFront {
    var snapBegan: DispatchTime?
    let queries = FocusInTarget.Queries(
      focused: { smixFocusedRawField(app) },
      root: {
        snapBegan = DispatchTime.now()
        // a snapshot that raises is one that failed: the query's answer stands
        var snapshot: AnyObject?
        _ = SmixRunCatching({ snapshot = (try? app.snapshot()).map { $0 as AnyObject } }, nil)
        return snapshot
      })
    look = smixGuarded("fill-focus-look") {
      let at = tapped.point.flatMap { FocusInTarget.place($0, in: smixRect(smixAppFrame(app))) }
      return FocusInTarget.lookByQuery(tapped: tapped, at: at, queries, smixSnapshotReader)
    } ?? FocusInTarget.notMade(.guardCaught)
    // the walk of the snapshot is the last thing a look does
    snapMs = snapBegan.map { SmixRunnerServer.msBetween($0, DispatchTime.now()) }
  }
  let ms = SmixRunnerServer.msBetween(t0, DispatchTime.now())
  for line in [FocusInTarget.madeLine(ms: ms, snapMs: snapMs, look), FocusInTarget.notMadeLine(look)].compactMap({ $0 }) {
    FileHandle.standardError.write(Data((line + "\n").utf8))
  }
  return look
}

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

// Cache of the currently-focused keyboard field's text length so
// the /clear handler can skip the snapshot-triggering `focused.value` read
// on the hot path. State is mutated only by handler closures (synchronous
// after the action returns) so contention is rare; NSLock keeps it sound
// across the async boundaries. Invalidation is conservative:
//   fill(text)       → length += text.count   (typeText APPENDS to existing)
//   pressKey('delete') → length = max(0, length-1)
//   pressKey(other)  → length = nil (return/tab/escape may change focus)
//   clear            → length = 0 (after deletes are sent)
//   tap (any)        → length = nil (navigation may dismiss/change field)
// Read at clear time: if length is nil OR selector isn't `_focused_`, the
// clear handler falls back to the snapshot read path. So an invalidated
// cache is always safe — at worst we lose the optimization.
private final class KeyboardCache: @unchecked Sendable {
  static let shared = KeyboardCache()
  private let lock = NSLock()
  private var _length: Int? = nil

  var length: Int? {
    lock.lock(); defer { lock.unlock() }
    return _length
  }

  func appendFill(_ text: String) {
    lock.lock(); defer { lock.unlock() }
    _length = (_length ?? 0) + text.count
  }

  func recordPressKey(_ key: String) {
    lock.lock(); defer { lock.unlock() }
    if key == "delete" {
      if let v = _length { _length = max(0, v - 1) }
    } else {
      // return / tab / escape / space / unknown may change focus
      _length = nil
    }
  }

  func recordClear() {
    lock.lock(); defer { lock.unlock() }
    _length = 0
  }

  func invalidate() {
    lock.lock(); defer { lock.unlock() }
    _length = nil
  }
}

func invalidateKeyboardFocus() {
  KeyboardCache.shared.invalidate()
}

func smixFill(
  on app: XCUIApplication, selectorText: String, text: String, scope: String?,
  dispatch: SmixRunnerServer.InputDispatchMode, clearFirst: Bool, typingFrequency: Int
) async -> SmixRunnerServer.KeyboardOutcome {
  let t0 = DispatchTime.now()
  // `key-events` skips focus resolution and types into whatever
  // holds focus. That is the whole point of the mode: it is for
  // fields the a11y tree cannot address, so resolving through the
  // a11y tree first would fail for exactly the callers who asked
  // for it.
  let resolveFocus = dispatch != .keyEvents
  // The selector that names nothing is the one this mode is about,
  // and it was the one excluded from it: `_focused_` skipped focus
  // resolution whatever `dispatch` said, so the documented default
  // never applied to it and `--force-key-events` changed nothing
  // for the case it exists for. The daemon send below then went
  // ahead unconditionally and answered ok — measured on the iOS
  // fixture with nothing focused: ok, 18 characters, no warnings,
  // the field still empty and no keyboard on screen. Android
  // answers not-found to the same flow.
  //
  // What counts as evidence is in `FillFocusPolicy`; what is
  // observed is here, because only this side can look.
  if selectorText == "_focused_" {
    let policyDispatch: FillFocusPolicy.Dispatch
    switch dispatch {
    case .keyEvents: policyDispatch = .keyEvents
    case .auto: policyDispatch = .auto
    case .a11y: policyDispatch = .a11y
    }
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
  }
  if resolveFocus && !selectorText.isEmpty && selectorText != "_focused_" {
    // Focus-tap can hit a vanished element (same
    // root cause as tapHandler). Guard the resolve+tap span; a
    // caught failure leaves the field unfocused and the daemon
    // send below simply targets whatever is focused (best-effort,
    // unchanged contract) instead of killing the runner.
    //
    // nil scope: default predicate resolution (the SDK posts /fill
    // with no `?include=`). "all-windows": when the default
    // predicate (which runs against the modal-masked single
    // app tree) finds nothing, fall back to the see-through set so
    // a typable field behind a native modal is still focus-tapped.
    _ = smixGuarded("fill-focus") { () -> Bool in
      let typablePredicate = smixTypablePredicate(for: .text(selectorText))
      var element = app.descendants(matching: .any).matching(typablePredicate).firstMatch
      if !element.exists {
        element = app.descendants(matching: .any).matching(smixTypable()).firstMatch
      }
      if element.exists {
        if !element.hasFocus { smixActivate(element) }
      } else if scope == "all-windows",
                let m = firstSeeThroughMatch(app: app, selector: .text(selectorText)) {
        if !m.hasFocus { smixActivate(m) }
      }
      return true
    }
  }
  let t1 = DispatchTime.now()
  do {
    // typeText appends, so a field with something in it ends up
    // holding the old value and the new one concatenated. In a
    // secure field that is invisible — the dots look right and
    // the login fails. Empty it first unless the caller asked to
    // append, using the same proportional delete count /clear
    // uses so this costs a field's length, not a fixed 64.
    if clearFirst {
      let count: Int
      if let cached = KeyboardCache.shared.length {
        count = max(cached + 4, 4)
      } else {
        let raw: String = smixGuarded("fill-clear-read") { () -> String in
          let focusedPred = NSPredicate(format: "hasKeyboardFocus == true")
          let focused = app.descendants(matching: .any).matching(focusedPred).firstMatch
          return (focused.exists ? focused.value as? String : nil) ?? ""
        } ?? ""
        count = max(raw.count + 4, 4)
      }
      let deletes = String(repeating: XCUIKeyboardKey.delete.rawValue, count: count)
      try await DaemonKeyboard.shared.sendString(deletes, typingFrequency: 200)
      KeyboardCache.shared.recordClear()
    }
    try await DaemonKeyboard.shared.sendString(text, typingFrequency: typingFrequency)
    let t2 = DispatchTime.now()
    // Track typed text length. clear's hot path reads this to
    // skip the snapshot-triggering focused.value read.
    KeyboardCache.shared.appendFill(text)
    return .success(
      focusMs: SmixRunnerServer.msBetween(t0, t1),
      daemonSendMs: SmixRunnerServer.msBetween(t1, t2)
    )
  } catch { return .notFound }
}

func smixClear(
  on app: XCUIApplication, selectorText: String, scope: String?
) async -> SmixRunnerServer.KeyboardOutcome {
  let t0 = DispatchTime.now()
  if !selectorText.isEmpty && selectorText != "_focused_" {
    // Guard the focus-tap span (vanished-element safe).
    // nil scope: default resolution (the SDK posts /clear with no
    // `?include=`).
    // "all-windows": see-through fallback when the masked single
    // app tree yields nothing (mirrors fillHandler).
    _ = smixGuarded("clear-focus") { () -> Bool in
      let typablePredicate = smixTypablePredicate(for: .text(selectorText))
      var element = app.descendants(matching: .any).matching(typablePredicate).firstMatch
      if !element.exists {
        element = app.descendants(matching: .any).matching(smixTypable()).firstMatch
      }
      if element.exists && !element.hasFocus { smixActivate(element) }
      else if !element.exists, scope == "all-windows",
              let m = firstSeeThroughMatch(app: app, selector: .text(selectorText)) {
        if !m.hasFocus { smixActivate(m) }
      }
      return true
    }
  }
  // Proportional delete count. Previously we always
  // sent max(value.count, 64) deletes = ~640ms minimum at
  // typingFrequency=100. Now scale to actual field content +
  // small overshoot, dropping clear of a 5-char field from
  // ~640ms → ~90ms (7× speedup on this operation).
  //
  // Hot path: when caller uses `_focused_` AND we have a
  // tracked text length from a prior fill/pressKey, skip the
  // snapshot-triggering `focused.value` read (~50-80ms). Cache is
  // invalidated by tap / non-delete pressKey so an out-of-sync
  // cache resolves to nil → falls back to the safe snapshot path.
  let count: Int
  if selectorText == "_focused_", let cached = KeyboardCache.shared.length {
    count = max(cached + 4, 4)
  } else {
    // The focused.value read triggers a snapshot
    // that can fail under modal masking. Guard it; a caught
    // failure falls back to the minimum delete count (4) — the
    // same conservative default as an empty field.
    let raw: String = smixGuarded("clear-read") { () -> String in
      let focusedPred = NSPredicate(format: "hasKeyboardFocus == true")
      let focused = app.descendants(matching: .any).matching(focusedPred).firstMatch
      return (focused.exists ? focused.value as? String : nil) ?? ""
    } ?? ""
    count = max(raw.count + 4, 4)
  }
  let deletes = String(repeating: XCUIKeyboardKey.delete.rawValue, count: count)
  let t1 = DispatchTime.now()
  do {
    try await DaemonKeyboard.shared.sendString(deletes, typingFrequency: 200)
    let t2 = DispatchTime.now()
    // Field is now empty.
    KeyboardCache.shared.recordClear()
    return .success(
      focusMs: SmixRunnerServer.msBetween(t0, t1),
      daemonSendMs: SmixRunnerServer.msBetween(t1, t2)
    )
  } catch { return .notFound }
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
    KeyboardCache.shared.invalidate()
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
    // Track keyboard cache: 'delete' decrements; others
    // (return/tab/escape/space) may change focus → invalidate.
    KeyboardCache.shared.recordPressKey(key)
    return .success(
      focusMs: SmixRunnerServer.msBetween(t0, t1),
      daemonSendMs: SmixRunnerServer.msBetween(t1, t2)
    )
  } catch { return .notFound }
}

func smixInputText(_ text: String) async -> Bool {
  do {
    try await DaemonKeyboard.shared.sendString(text, typingFrequency: 200)
    // typeText APPENDS to existing field content — same cache
    // bookkeeping as fillHandler so clear's hot path stays accurate.
    KeyboardCache.shared.appendFill(text)
    return true
  } catch { return false }
}

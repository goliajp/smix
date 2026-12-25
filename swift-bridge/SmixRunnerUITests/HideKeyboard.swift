import Foundation
import SmixRunnerCore
import XCTest

// POST /hide-keyboard. Idempotent — keyboard already absent is a no-op
// success. Typical use: an explicit `hideKeyboard` step between a
// text-input fill and a subsequent tap, when the on-screen keyboard would
// otherwise mask the next target.
func smixHideKeyboard(app: XCUIApplication, deadline: Date?) -> HideKeyboardRoute.Outcome {
  // No one gesture dismisses every keyboard, so a chain of strategies
  // that checks after each whether the keyboard is actually gone.
  // Every strategy records itself, so a failure can say what was
  // attempted rather than only that something was.
  var tried: [String] = []
  let outcome: HideKeyboardRoute.Outcome? = smixGuarded("hide-keyboard") {
    let keyboard = KeyboardObservation(app: app)
    if let initial = keyboard.initialOutcome(deadline: deadline) { return initial }
    // The host stops listening at `deadline`. A strategy started after
    // it answers nobody: on a slow simulator the whole chain passed
    // 15 s and the host reported a step that "may have acted".
    func spent() -> Bool { deadline.map { Date() >= $0 } ?? false }
    func stopped() -> HideKeyboardRoute.Outcome {
      HideKeyboardRoute.afterLastRead(
        onScreen: keyboard.onScreen(), focusHeld: keyboard.focusHeld(), tried: tried
      ) {
        (tried.isEmpty
          ? "stopped before trying anything"
          : "tried \(tried.joined(separator: ", ")); stopped there")
          + ", because the host's time for this step ran out"
      }
    }
    // Each strategy already knew how to check its own work — it
    // just slept a flat 0.5s first and then looked exactly once.
    // Polling the same check returns as soon as the keyboard is
    // actually gone (and gives a slow dismissal more than 0.5s,
    // which the old shape would have called a failure).
    // Gone, or minimized below the display: either way nothing on
    // screen is covered any more. And the field let go of focus: a
    // keyboard that only left the tree for a moment does not count.
    // Measured on iOS 27, a touch on the Passwords bar took the
    // keyboard out of the tree for 0.96-1.0 s while the field kept
    // focus throughout, and then it came back.
    func keyboardGone() -> Bool {
      var until = Date().addingTimeInterval(1.0)
      if let deadline, deadline < until { until = deadline }
      let budget = PollBudget(limit: until.timeIntervalSinceNow)
      while true {
        Thread.sleep(forTimeInterval: 0.05)
        let began = budget.look()
        if !keyboard.onScreen() && !keyboard.focusHeld() { return true }
        if budget.spent(by: began) { return false }
      }
    }
    let area = keyboard.focusedTextView()
    let areaText = area?.value as? String
    func textChanged(by what: String, gone: Bool) -> HideKeyboardRoute.Outcome? {
      guard let area, area.exists,
        KeyboardDismissDrag.typed(before: areaText, after: area.value as? String)
      else { return nil }
      return .textChanged(by: what, field: keyboard.name(of: area), keyboardGone: gone)
    }
    // First: the keyboard's own Return or Done key, the two that mean
    // "finished typing". A return key named for an action — Go, Search,
    // Continue, Next — is the field's submit: on a sign-in form Go signs in
    // and Continue sends the address, so putting the keyboard away must not
    // press it. Looked up by identifier, measured on iOS 27: a plain return
    // key is "Return", Go is "Go", Next is "Next:".
    // In a text view both write a new line unless the app takes them, so
    // there they are the last thing tried.
    func pressReturnOrDone() -> HideKeyboardRoute.Outcome? {
      for keyName in ["Return", "Done"] {
        if spent() { return stopped() }
        let key = app.keyboards.buttons[keyName]
        if key.exists {
          tried.append("key:\(keyName)")
          smixActivate(key)
          let gone = keyboardGone()
          if let changed = textChanged(by: "the \(keyName) key", gone: gone) { return changed }
          if gone { return .dismissed(by: "key:\(keyName)") }
        }
      }
      return nil
    }
    if area == nil, let ended = pressReturnOrDone() { return ended }
    // Then: an iPad keyboard's own key for going away, bottom right. It
    // puts the keyboard down and nothing else; a touch outside the keyboard
    // on an iPad can land outside a popover card and close the card.
    if spent() { return stopped() }
    let hideKey = app.keyboards.buttons
      .matching(smixPredicate(for: .text("Hide keyboard")))
      .firstMatch
    if hideKey.exists {
      tried.append("key:Hide keyboard")
      smixActivate(hideKey)
      // This key lowers the keyboard and leaves the field its focus — the
      // field is still the one being typed into, from a hardware keyboard
      // or the next tap. Off the screen is what it is asked to do.
      var until = Date().addingTimeInterval(1.0)
      if let deadline, deadline < until { until = deadline }
      while keyboard.onScreen() && Date() < until { Thread.sleep(forTimeInterval: 0.05) }
      if !keyboard.onScreen() {
        return .dismissed(by: "key:Hide keyboard (the field keeps its focus)")
      }
    }
    // Then: drag the focused field's scroll view down into the
    // keyboard. A form whose scroll view dismisses the keyboard by drag
    // (SwiftUI `.scrollDismissesKeyboard(.interactively)`) ignores a
    // touch outside the keyboard, and on a form a touch can land on the
    // other field; a drag only scrolls the content, so it comes before
    // the touches. Only where something that scrolls holds the field, a
    // text view being its own scroller — anywhere else a drag has
    // nothing to dismiss and could move something.
    if spent() { return stopped() }
    #if os(tvOS)
    // a television takes no touch at a point, so neither the drag nor the
    // touch above the keyboard below can be made
    tried.append("drag and touch skipped: tvOS has no touch at a point")
    #else
    for kinds in KeyboardDismissDrag.scrollerOrder {
      if spent() { return stopped() }
      // read again for each: the drag before may have scrolled the form
      guard let field = keyboard.focusedElement() else { break }
      guard let plan = KeyboardDismissDrag.plan(
        focused: field.frame, scrollers: kinds.flatMap(keyboard.elements(of:)).map(\.frame),
        keyboard: app.keyboards.firstMatch.frame, app: smixAppFrame(app))
      else { continue }
      tried.append("drag-into-keyboard")
      let (before, name) = (field.value as? String, keyboard.name(of: field))
      let from = app.coordinate(withNormalizedOffset:
        CGVector(dx: plan.start.x, dy: plan.start.y))
      let to = app.coordinate(withNormalizedOffset:
        CGVector(dx: plan.end.x, dy: plan.end.y))
      // Fast: a slow drag lets the keyboard spring back.
      from.press(forDuration: 0.05, thenDragTo: to,
                 withVelocity: .fast, thenHoldForDuration: 0)
      let gone = keyboardGone()
      if let changed = textChanged(by: "the drag into the keyboard", gone: gone) {
        return changed
      }
      if gone { return .dismissed(by: "drag-into-keyboard") }
      if let still = keyboard.focusedElement(), keyboard.name(of: still) == name,
        KeyboardDismissDrag.typed(before: before, after: still.value as? String)
      {
        return .textChanged(
          by: "the drag into the keyboard", field: name, keyboardGone: false)
      }
    }
    // Then: touch outside the keyboard, just above its own top
    // edge. RN's Keyboard.dismiss responds to an outside touch, and
    // this used to aim at a flat 15% of the app frame — which on a
    // login form is where the OTHER field is, so the touch moved
    // focus instead of releasing it and the keyboard stayed up. The
    // keyboard knows where it is; ask it, bar above the keys included,
    // and touch the nearest spot above it that nothing acts on
    // (KeyboardOutsideTouch).
    if spent() { return stopped() }
    switch keyboard.freeSpotAbove() {
    case .success(let at):
      tried.append("tap-above-keyboard")
      app.coordinate(withNormalizedOffset: CGVector(dx: at.x, dy: at.y)).tap()
      if keyboardGone() { return .dismissed(by: "tap-above-keyboard") }
    case .failure(let why):
      tried.append("tap-above-keyboard skipped: \(why.said)")
    }
    #endif
    if area != nil, let ended = pressReturnOrDone() { return ended }
    // No swipe on the keyboard itself: a drag that starts on the keys
    // is slide typing. Measured 2026-09-28, one put "gu" into an empty
    // field and left the keyboard up.
    // One more read before saying it stayed: the last strategy looked
    // for a second, and a dismissal can finish after that.
    return HideKeyboardRoute.afterLastRead(
      onScreen: keyboard.onScreen(), focusHeld: keyboard.focusHeld(), tried: tried
    ) {
      // Name what still holds the keyboard up, because "it did not
      // close" and "this field is still first responder" send the
      // caller to different places; and the return key when it is one
      // not pressed here, which may be the only way this field lets go.
      let keys = app.keyboards.buttons.allElementsBoundByIndex.map {
        (identifier: $0.identifier, frame: $0.frame)
      }
      let returnKey = KeyboardReturnKey.untried(buttons: keys, tried: ["Return", "Done"])
        .map { "; return key: \($0), the field's own submit, not pressed" } ?? ""
      return "tried \(tried.joined(separator: ", ")); focus: \(keyboard.focusName())\(returnKey)"
    }
  }
  // A caught exception is not evidence the keyboard is up.
  return outcome ?? .couldNotTell(
    why: "XCUITest raised while dismissing; the keyboard's state was never established")
}

private struct KeyboardObservation {
  let app: XCUIApplication

  func onScreen() -> Bool {
    let kb = app.keyboards.firstMatch
    return kb.exists
      && HideKeyboardRoute.keyboardOnScreen(keyboard: kb.frame, app: smixAppFrame(app))
  }
  func focusedElement() -> XCUIElement? {
    let found = app.descendants(matching: .any)
      .matching(NSPredicate(format: "hasKeyboardFocus == true"))
      .firstMatch
    return KeyboardFocusChoice.pick(
      byPredicate: found.exists ? found : nil, textViewsHoldingFocus: [])
  }
  /// The text view that holds the focus, by its place among the text views,
  /// so that it can still be read once it has let the focus go.
  func focusedTextView() -> XCUIElement? {
    guard let focused = focusedElement(), focused.elementType == .textView else { return nil }
    let frame = focused.frame
    let areas = app.textViews
    let at = areas.allElementsBoundByIndex.firstIndex { $0.frame == frame }
    return at.map { areas.element(boundBy: $0) }
  }
  func name(of element: XCUIElement) -> String {
    element.identifier.isEmpty ? element.label : element.identifier
  }
  func focusHeld() -> Bool { focusedElement() != nil }
  func focusName() -> String {
    guard let focused = focusedElement() else { return "nothing reports keyboard focus" }
    return name(of: focused)
  }
  func elements(of kind: KeyboardDismissDrag.ScrollerKind) -> [XCUIElement] {
    switch kind {
    case .scrollView: return app.scrollViews.allElementsBoundByIndex
    case .table: return app.tables.allElementsBoundByIndex
    case .collectionView: return app.collectionViews.allElementsBoundByIndex
    case .textView: return app.textViews.allElementsBoundByIndex
    }
  }

  struct NoSpot: Error { let said: String }

  /// The nearest spot above the keyboard that nothing acts on.
  func freeSpotAbove() -> Result<CGPoint, NoSpot> {
    let kbFrame = app.keyboards.firstMatch.frame
    let appFrame = smixAppFrame(app)
    do {
      let snap = try app.snapshot()
      func all(_ s: XCUIElementSnapshot) -> [XCUIElementSnapshot] {
        [s] + s.children.flatMap(all)
      }
      let nodes = all(snap)
      let kbWindow = snap.children.first { w in
        w.elementType == .window && all(w).contains { $0.elementType == .keyboard }
      }
      // a control under the touch acts on it; text and plain views do not
      let acts: Set<XCUIElement.ElementType> = [
        .button, .link, .cell, .textField, .secureTextField, .textView, .searchField,
        .switch, .toggle, .slider, .stepper, .segmentedControl, .picker, .pickerWheel,
        .datePicker, .tab, .menuItem, .menuButton, .popUpButton, .checkBox,
        .radioButton, .comboBox, .incrementArrow, .decrementArrow, .key,
      ]
      if let kbWindow, kbFrame.height > 0 {
        let kbTop = KeyboardExtent.top(
          keyboard: kbFrame, window: kbWindow.frame, frames: all(kbWindow).map(\.frame))
        // a popover's dismiss region acts too: a touch on it closes the card
        let actionable = nodes.filter {
          acts.contains($0.elementType) || $0.identifier == "PopoverDismissRegion"
        }.map(\.frame)
        if kbTop > appFrame.minY,
           let at = KeyboardOutsideTouch.point(
             keyboardTop: kbTop, app: appFrame, actionable: actionable) {
          return .success(at)
        }
        return .failure(NoSpot(said: "no free spot above the keyboard"))
      }
      return .failure(NoSpot(said: "no window in the tree holds the keyboard"))
    } catch {
      return .failure(NoSpot(said: "the screen could not be read (\(error))"))
    }
  }

  func initialOutcome(deadline: Date?) -> HideKeyboardRoute.Outcome? {
    // A field that holds focus with no keyboard in the tree yet is a
    // keyboard on its way in. On a simulator just booted the first keyboard
    // comes up slowly: a tap on a field and an immediate hideKeyboard found
    // no keyboard, answered that there was nothing to hide, and the keyboard
    // arrived after and stayed (three fresh boots of three, iOS 27). With
    // nothing holding focus no keyboard is coming, and that answer is
    // given at once, as before.
    if !app.keyboards.firstMatch.exists {
      guard focusHeld() else { return .alreadyGone }
      var budget: TimeInterval = 2.0
      if let deadline { budget = min(budget, deadline.timeIntervalSinceNow) }
      let began = Date()
      var looks: [FocusArrival.Look] = []
      arriving: while true {
        let at = Date().timeIntervalSince(began)
        looks.append(FocusArrival.Look(
          at: at, focus: true, keyboard: app.keyboards.firstMatch.exists))
        switch FocusArrival.verdict(looks, awaiting: .keyboard, budget: budget) {
        case .arrived: break arriving
        case .never: return .alreadyGone
        case .keepLooking: Thread.sleep(forTimeInterval: 0.1)
        }
      }
    }
    // Below the screen is either minimized or still on its way in, and
    // one look cannot tell which: watch it until it settles somewhere.
    // On its way in it does not move first — measured on a simulator
    // that minimizes its keyboard, right after typing it sat still at
    // y=918 for 0.9-1.0 s and then appeared on the screen in one step.
    // So "unmoved" has to outlast that by a margin before it means
    // minimized.
    if !onScreen() {
      let hold: TimeInterval = 2.5
      let began = Date()
      var looks: [(at: TimeInterval, sighting: HideKeyboardRoute.KeyboardSighting)] = []
      var verdict: HideKeyboardRoute.OffScreenVerdict?
      while verdict == nil {
        let kb = app.keyboards.firstMatch
        let sighting: HideKeyboardRoute.KeyboardSighting = !kb.exists
          ? .gone
          : HideKeyboardRoute.keyboardOnScreen(keyboard: kb.frame, app: smixAppFrame(app))
            ? .onScreen : .offScreen(kb.frame)
        looks.append((Date().timeIntervalSince(began), sighting))
        verdict = HideKeyboardRoute.offScreenVerdict(looks, hold: hold)
        if verdict != nil { break }
        // Still moving after this long, or out of the host's time: not
        // settled, so it is treated as a keyboard to dismiss.
        if Date().timeIntervalSince(began) >= 4.0 { break }
        if let deadline, Date() >= deadline { break }
        Thread.sleep(forTimeInterval: 0.1)
      }
      switch verdict {
      case .gone?:
        return .alreadyGone
      case .minimized(let f)?:
        return .offScreen(
          focus: focusName(),
          seen: "at y=\(Int(f.minY)), \(Int(f.height)) tall, below an app "
            + "\(Int(smixAppFrame(app).height)) tall, unmoved for \(hold) s")
      case .onScreen?, nil:
        break
      }
    }
    return nil
  }
}

import XCTest
import SmixRunnerCore

/// The predicate for a selector form, for every query that looks an
/// element up by a caller's value.
///
/// Which kind is `SelectorMatch.plan`'s to say. A value with a line break
/// gets a block: a block cannot be evaluated anywhere but here, against
/// the snapshot XCUITest holds, which is where the tree reads that label
/// from too.
func smixPredicate(for selector: RouteSelector) -> NSPredicate {
  switch SelectorMatch.plan(for: selector) {
  case .format(let format, let arguments):
    return NSPredicate(format: format, argumentArray: arguments)
  case .snapshotCompare(let fields, let value):
    return NSPredicate { evaluated, _ in
      guard let attributes = evaluated as? XCUIElementAttributes else { return false }
      return SelectorMatch.holds(
        fields: fields, value: value,
        label: { attributes.label }, identifier: { attributes.identifier })
    }
  }
}

/// A text field, a secure field, a search field or a text view.
func smixTypable() -> NSPredicate {
  NSPredicate(format:
    "elementType == 49 OR elementType == 50 OR elementType == 52 OR elementType == 45")
}

/// `selector`, and something that can be typed into.
func smixTypablePredicate(for selector: RouteSelector) -> NSPredicate {
  NSCompoundPredicate(andPredicateWithSubpredicates: [smixPredicate(for: selector), smixTypable()])
}

// Element-resolution source selector (`?include=all-windows`).
//
// When a native modal overlay sits in front of the bound app, iOS
// accessibility MASKS the content beneath it out of the single-app element
// tree that `app.descendants(matching: .any).matching(predicate)` walks,
// so /find and /tap return 404. That masked content is still reachable at
// XCUITest's lower flat-enumeration layer
// (`descendants(.any).allElementsBoundByAccessibilityElement` plus
// per-window descendants) — which is exactly the element set
// `buildAllWindowsSnapshot` collects. This resolver enumerates that
// see-through set and returns the first element the selector matches,
// giving /find and /tap the same reach through an overlay that
// `/tree?include=all-windows` already has.
//
// nil scope (no `?include=`) ⇒ the caller keeps its default
// `app.descendants(.any)` query. The SDK runner-client posts /find & /tap
// WITHOUT a query, so every existing flow resolves through that path.
//
// Why a flat probe and not `.matching(predicate)` over the see-through
// set: an XCUIElementQuery's `.matching` re-runs against the live single
// app-element tree (the very tree the modal masks). The see-through
// reach only exists at the per-element `allElementsBoundByAccessibility
// Element` / per-window-`descendants` enumeration layer, so we must
// enumerate THERE and test each element in-process. Each read is wrapped
// by the caller's `smixGuarded` span (the main-thread ObjC trampoline) so
// a vanished element during enumeration maps to the existing not-found
// wire shape, never a runner kill.
/// `selector` rather than a bare string: the flat enumeration has to
/// apply the same form-to-match rule as the predicate path, or the
/// all-windows scope would answer a different question than the default
/// one for the same request.
func firstSeeThroughMatch(
  app: XCUIApplication, selector: RouteSelector
) -> XCUIElement? {
  let fields = SelectorMatch.fields(of: selector)
  let value = selector.raw
  // an element's own `label` is not the tree's for a UIKit label with a
  // line break; its snapshot's is, at the cost of a snapshot an element
  let fromSnapshot = SelectorMatch.hasLineBreak(value)
  func matches(_ el: XCUIElement) -> Bool {
    // `.exists` is required before `.label`/`.identifier`; a stale handle
    // from a prior enumeration frame can otherwise throw. Mirrors the
    // `guard el.exists` in buildAllWindowsSnapshot.
    guard el.exists else { return false }
    if fromSnapshot {
      guard let snapshot = try? el.snapshot() else { return false }
      return SelectorMatch.holds(
        fields: fields, value: value,
        label: { snapshot.label }, identifier: { snapshot.identifier })
    }
    return SelectorMatch.holds(
      fields: fields, value: value,
      label: { el.label }, identifier: { el.identifier })
  }
  // A value with a line break is asked of a query first. The flat
  // enumeration below reads each element's attributes as they are now,
  // and for a UIKit label over several lines those do not hold the label
  // the tree shows; a query's block predicate reads the snapshot, which
  // does. What the enumeration alone reaches (content a modal masks out
  // of that snapshot) is still asked of it afterwards.
  if fromSnapshot {
    let predicate = smixPredicate(for: selector)
    let roots = [app] + app.windows.allElementsBoundByIndex.filter { $0.exists } + [smixSystemUI()]
    for root in roots {
      let el = root.descendants(matching: .any).matching(predicate).firstMatch
      if el.exists { return el }
    }
  }
  // 1. Flat fallback first: the layer that reaches content masked out of
  //    BOTH the app snapshot AND the per-window snapshots (content behind
  //    any opaque native modal overlay). Same enumeration as
  //    buildAllWindowsSnapshot's `flat`.
  let flat = app.descendants(matching: .any)
    .allElementsBoundByAccessibilityElement
  for el in flat where matches(el) { return el }
  // 2. Per-window descendants: a modal often lives in its own window;
  //    sibling windows still expose the underlying content tree. Same
  //    windows enumeration as buildAllWindowsSnapshot.
  for window in app.windows.allElementsBoundByIndex where window.exists {
    let wdesc = window.descendants(matching: .any)
      .allElementsBoundByAccessibilityElement
    for el in wdesc where matches(el) { return el }
  }
  // 3. SpringBoard: an `xcrun simctl openurl` confirm alert ("Open in…?")
  //    lives in com.apple.springboard, NOT the runner-bound app — neither
  //    `app.descendants` nor `app.windows` reach it. The see-through path
  //    here lets `/tap?include=all-windows` resolve and hit a SpringBoard
  //    alert button — acting on a system popup is a core flat capability,
  //    not driver-specific. Same matcher; same `smixGuarded` span at the
  //    caller guards mid-enumeration vanish.
  let springboard = smixSystemUI()
  let sbDesc = springboard.descendants(matching: .any)
    .allElementsBoundByAccessibilityElement
  for el in sbDesc where matches(el) { return el }
  return nil
}

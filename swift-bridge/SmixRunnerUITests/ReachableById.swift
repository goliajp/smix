import XCTest
import SmixRunnerCore

/// The element under `identifier` a touch reaches, buttons first.
///
/// Several elements can carry one identifier: an iPad card's back button
/// and the list's own behind it. Asked for by subscript, XCUITest refuses
/// the pair as "multiple matching elements" — read as not found — and the
/// first match is the one the card covers. So every match is looked at, and
/// the first a touch reaches is taken; failing that, the first.
///
/// With a bound the looks go on for that long, and `reach` is tried on what
/// each look takes: an element no touch reaches yet is looked for again, as
/// one not there yet is. Without a bound a button is waited for and then
/// anything of the name (`TargetLook.unboundedButtonMs`, `unboundedAnyMs`),
/// and `reach` is tried once. Each look and each try runs in a guard of its
/// own, so an element that vanishes under one costs that one and not the rest.
/// With `pastBound` the time left is read between the look's asks too, in
/// the order `TapByIdAsks.look` gives them.
func smixReachableById(
  _ app: XCUIApplication, _ identifier: String, lookBoundMs: Int?, pastBound: PastBound?,
  reach: @escaping (XCUIElement) -> TargetLook.Reach<XCUIElement>
) -> TargetLook.Ending<XCUIElement> {
  let byId = smixPredicate(for: .id(identifier))
  let buttons = app.buttons.matching(byId)
  let any = app.descendants(matching: .any).matching(byId)
  let guardedReach = { (found: XCUIElement) -> TargetLook.Reach<XCUIElement> in
    smixGuarded("tap-by-id-reach") { reach(found) } ?? .raised
  }
  guard let lookBoundMs else {
    let found: XCUIElement? = smixGuarded("tap-by-id-look") { () -> XCUIElement? in
      if buttons.firstMatch.exists || buttons.firstMatch.waitForExistence(timeout: Double(TargetLook.unboundedButtonMs) / 1000) {
        return smixPick(buttons) ?? buttons.firstMatch
      }
      guard any.firstMatch.exists
        || any.firstMatch.waitForExistence(timeout: Double(TargetLook.unboundedAnyMs) / 1000)
      else { return nil }
      return smixPick(any) ?? any.firstMatch
    } ?? nil
    // without a bound the host is older than `seen`, so not found and raised
    // are not told apart
    guard let found else { return .raised }
    switch guardedReach(found) {
    case .reached(let element): return .reached(element)
    case .notYet: return .sawUnreachable
    case .stillMoving: return .sawMoving
    case .raised: return .raised
    case .ranOut: return .ranOut(.element)
    }
  }
  let ranOut = { pastBound?.ranOut == true }
  return TargetLook.run(
    "/tap-by-id \(identifier.debugDescription)", boundMs: lookBoundMs, pastBound: pastBound,
    look: {
      smixGuarded("tap-by-id-look") {
        TapByIdAsks.look(buttons: smixMatches(buttons), any: smixMatches(any), ranOut: ranOut)
      } ?? .raised
    },
    reach: guardedReach)
}

private func smixMatches(_ query: XCUIElementQuery) -> TapByIdAsks.Matches<XCUIElement> {
  TapByIdAsks.Matches(
    exists: { query.firstMatch.exists }, all: { query.allElementsBoundByIndex },
    first: { query.firstMatch }, reaches: { $0.isHittable })
}

private func smixPick(_ query: XCUIElementQuery) -> XCUIElement? {
  let all = query.allElementsBoundByIndex
  return all.count == 1 ? query.firstMatch : TargetLook.pick(all, reaches: { $0.isHittable })
}

/// Whether `/tap`'s element is there, waited for when no bound was
/// sent or looked for until `lookBoundMs`; nil when XCUITest raised out of
/// the last look, which then says nothing of it.
///
/// `exists` is asked before anything else: it is one read, and
/// `waitForExistence` takes about a second at least even for an element that
/// is already there (1072 ms measured on a Settings row).
func smixAppears(_ element: XCUIElement, name: String, lookBoundMs: Int?) -> Bool? {
  guard let lookBoundMs else {
    return smixGuarded("tap-look") {
      element.exists || element.waitForExistence(timeout: Double(TargetLook.unboundedTapMs) / 1000)
    }
  }
  var raised = false
  let seen: Bool? = TargetLook.run(
    "/tap \(name.debugDescription)", boundMs: lookBoundMs,
    look: {
      let saw: TargetLook.Saw<Bool>? = smixGuarded("tap-look") {
        element.exists ? .preferred(true) : .nothing
      }
      raised = saw == nil
      return saw ?? .raised
    })
  return seen == true ? true : raised ? nil : false
}

import Foundation

/// The order of a `/tap-by-id`'s asks to XCUITest before its press, each ask
/// a closure, with the time past the bound read between every two of them.
public enum TapByIdAsks {
  /// The elements of one name, as one query asks for them.
  public struct Matches<Element> {
    /// Whether there is any: one read, the cheap question.
    public let exists: () -> Bool
    public let all: () -> [Element]
    /// The match a query of one element answers with.
    public let first: () -> Element
    public let reaches: (Element) -> Bool

    public init(
      exists: @escaping () -> Bool, all: @escaping () -> [Element],
      first: @escaping () -> Element, reaches: @escaping (Element) -> Bool
    ) {
      (self.exists, self.all, self.first, self.reaches) = (exists, all, first, reaches)
    }
  }

  public enum Seen<Element> {
    case none
    case element(Element)
    /// the time ran out between two asks, and the look was not read
    case cut
  }

  /// The match one look takes: among several the first a touch reaches,
  /// else the first.
  public static func seen<Element>(_ matches: Matches<Element>, ranOut: () -> Bool) -> Seen<Element> {
    guard matches.exists() else { return .none }
    if ranOut() { return .cut }
    let all = matches.all()
    if all.count == 1 { return .element(matches.first()) }
    for element in all {
      if ranOut() { return .cut }
      if matches.reaches(element) { return .element(element) }
    }
    return all.first.map { .element($0) } ?? .none
  }

  /// One look: a button of the name first, then anything of it.
  public static func look<Element>(
    buttons: Matches<Element>, any: Matches<Element>, ranOut: () -> Bool
  ) -> TargetLook.Saw<Element> {
    switch seen(buttons, ranOut: ranOut) {
    case .element(let button): return .preferred(button)
    case .cut: return .cut
    case .none: break
    }
    if ranOut() { return .cut }
    switch seen(any, ranOut: ranOut) {
    case .element(let element): return .other(element)
    case .cut: return .cut
    case .none: return .nothing
    }
  }

  /// `found` where a touch reaches it. `scroll` swipes it into view and
  /// says whether that reached it and the element as last asked for;
  /// `settle` waits out the glide after the swipes.
  public static func reach<Element>(
    _ found: Element, canSwipe: Bool, ranOut: () -> Bool, hittable: (Element) -> Bool,
    scroll: () -> (reached: Bool, current: Element), settle: (Element) -> Void
  ) -> TargetLook.Reach<Element> {
    // a television brings an element into view by focusing it, which the
    // activation does; there is nothing to swipe
    guard canSwipe && !hittable(found) else { return .reached(found) }
    if ranOut() { return .ranOut }
    let (reached, current) = scroll()
    if ranOut() { return .ranOut }
    guard reached else { return .notYet }
    settle(current)
    return ranOut() ? .ranOut : .reached(current)
  }

  /// The scroll views `ScrollIntoView.run` goes over: `frame` reads where
  /// the element is, then the views are asked for; none once the time ran
  /// out between.
  public static func views<View>(ranOut: () -> Bool, frame: () -> Void, views: () -> [View]) -> [View] {
    frame()
    return ranOut() ? [] : views()
  }

  /// The way `view` is swiped: whether it is still there, then which way
  /// the element lies from it; nil once the time ran out between.
  public static func towards<View, Way>(
    _ view: View, ranOut: () -> Bool, exists: (View) -> Bool, way: (View) -> Way?
  ) -> Way? {
    guard exists(view), !ranOut() else { return nil }
    return way(view)
  }

  /// Wait for the glide after the last swipe to end: the element's middle
  /// read every `pause` until two reads in a row move it less than half a
  /// point, for `ScrollIntoView.settleMs` at most. `midX` is nil when the
  /// element could not be read, which ends the wait.
  public static func settle(
    record: TapByIdRecord, ranOut: () -> Bool, pause: () -> Void, midX: () -> Double?
  ) {
    var previous: Double?
    var stable = 0
    while !record.settleSpent && !ranOut() {
      pause()
      if ranOut() { break }
      guard let x = midX() else { break }
      if let p = previous, abs(x - p) < 0.5 {
        stable += 1
        if stable >= 2 { break }
      } else {
        stable = 0
      }
      previous = x
    }
  }
}

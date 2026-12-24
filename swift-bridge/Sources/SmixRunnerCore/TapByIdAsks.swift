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

  /// What `settle` read of the glide after the last swipe.
  public enum Glide: Equatable {
    case ended
    /// the last read found the element somewhere else than the one before
    case moving
    /// the element could not be read, or the wait ended before a second read
    case unread
  }

  /// `found` where a touch reaches it. `scroll` swipes it into view and
  /// says whether that reached it and the element as last asked for;
  /// `settle` waits out the glide after the swipes and says how it ended.
  ///
  /// `swiped` says whether this call has sent a swipe, at this look or an
  /// earlier one. The glide it leaves can bring the element under a touch at
  /// a later look, and a touch on a gliding scroll view only stops it: the
  /// app counts no press. So nothing is touched before the glide ended, and
  /// then only where a touch still reaches it, since the glide can carry the
  /// element past.
  public static func reach<Element>(
    _ found: Element, canSwipe: Bool, ranOut: () -> Bool, swiped: () -> Bool,
    hittable: (Element) -> Bool,
    scroll: () -> (reached: Bool, current: Element), settle: (Element) -> Glide
  ) -> TargetLook.Reach<Element> {
    // a television brings an element into view by focusing it, which the
    // activation does; there is nothing to swipe
    guard canSwipe else { return .reached(found) }
    var current = found
    if hittable(found) {
      guard swiped() else { return .reached(found) }
    } else {
      if ranOut() { return .ranOut }
      let scrolled = scroll()
      if ranOut() { return .ranOut }
      guard scrolled.reached else { return .notYet }
      current = scrolled.current
    }
    if ranOut() { return .ranOut }
    let glide = settle(current)
    if ranOut() { return .ranOut }
    guard swiped() else { return .reached(current) }
    if glide == .moving { return .stillMoving }
    guard glide == .ended && hittable(current) else { return .notYet }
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

  /// Less than one pixel of any screen, in points.
  static let stillWithin = 0.1

  /// Wait for the glide after the last swipe to end, and say how the wait ended:
  /// the element's middle is read every `pause` until two reads in a row find
  /// it where the read before did, on both axes. A read that finds it moved
  /// once `ScrollIntoView.settleMs` is spent ends the wait; reads that are
  /// only slow do not, since they say nothing of a motion. `middle` is nil
  /// when the element could not be read, which ends the wait and is no
  /// reading of a still element.
  ///
  /// A call that swiped nothing left no glide: it waits for
  /// `ScrollIntoView.settleMs` at most, for the position to the side alone.
  public static func settle(
    record: TapByIdRecord, ranOut: () -> Bool, pause: () -> Void,
    middle: () -> (x: Double, y: Double)?
  ) -> Glide {
    let swiped = record.swiped
    var previous: (x: Double, y: Double)?
    var stable = 0
    while !ranOut() && (swiped || !record.settleSpent) {
      pause()
      if ranOut() { break }
      guard let at = middle() else { break }
      if let p = previous {
        let (dx, dy) = (abs(at.x - p.x), abs(at.y - p.y))
        let still = swiped ? dx < stillWithin && dy < stillWithin : dx < 0.5
        stable = still ? stable + 1 : 0
        if stable >= 2 { return .ended }
        if !still && record.settleSpent { return .moving }
      }
      previous = at
    }
    return .unread
  }
}

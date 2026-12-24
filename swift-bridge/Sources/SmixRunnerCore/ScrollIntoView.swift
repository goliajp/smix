import Foundation

/// The swipes that bring an element off the screen onto it.
public enum ScrollIntoView {
  /// One round swipes every scroll view the element lies outside of.
  public static let maxRounds = 8

  /// How long new swipes go on being sent: twice the 4341 ms eight rounds of
  /// swipes took on an iOS simulator. The host's `SCROLL_INTO_VIEW_MS`.
  public static let limitMs: Int = 8682

  /// How long one try waits for a glide that goes on after the last swipe; a
  /// target still gliding then is looked for again.
  public static let settleMs: Int = 2000

  /// Swipe until `reached` or until the rounds or the time are used up;
  /// whether it was reached. The rounds and the time are counted over every
  /// run on one record: a tap that tries again swipes no more than one would. `towards` is the swipe a view needs, nil when the
  /// element is not outside it. The limit is read before each swipe and not
  /// each round, since one round can be several swipes. `ranOut` is read
  /// between every two of the other calls, which each ask XCUITest; once it
  /// says the time is up nothing more is asked and the element is not
  /// reached.
  public static func run<View>(
    limitMs: Int = ScrollIntoView.limitMs, record: TapByIdRecord,
    ranOut: () -> Bool = { false },
    reached: () -> Bool, views: () -> [View], towards: (View) -> (() -> Void)?
  ) -> Bool {
    record.scrollBegan()
    defer { record.scrollEnded() }
    rounds: while !ranOut() && !reached() && record.rounds < maxRounds {
      var swiped = false
      if ranOut() { return false }
      for view in views() {
        if ranOut() { return false }
        guard let swipe = towards(view) else { continue }
        if record.scrollMs >= limitMs { break rounds }
        if ranOut() { return false }
        record.swipe(opensRound: !swiped)
        swiped = true
        swipe()
        if ranOut() { return false }
        if reached() { break }
      }
      if !swiped { break }
    }
    return !ranOut() && reached()
  }
}

/// What a tap by id did and for how long, kept outside the block XCUITest can
/// raise out of: a tap that fails half way still says what it had done.
public final class TapByIdRecord {
  private let now: () -> Date
  private var looked: Span
  private var scroll: Span?
  /// the swiping of the runs before this one
  private var scrolledMs = 0
  private var settle: Span?
  /// the waits for a glide before this one
  private var settledMs = 0
  private(set) var rounds = 0
  private var timeRanOut = false
  private var swipes = 0

  private struct Span {
    let began: Date
    var ended: Date?
    func ms(_ now: Date) -> Int {
      Int(((ended ?? now).timeIntervalSince(began) * 1000).rounded())
    }
  }

  /// The looking begins when the record is made.
  public init(now: @escaping () -> Date = TargetLook.Clock.steadyNow()) {
    self.now = now
    looked = Span(began: now())
  }

  public func lookEnded() { looked.ended = now() }
  public func settleBegan() {
    let at = now()
    settledMs += settle?.ms(at) ?? 0
    settle = Span(began: at)
  }
  public func settleEnded() { settle?.ended = now() }
  /// Whether this settle has had `ScrollIntoView.settleMs`.
  public var settleSpent: Bool { (settle?.ms(now()) ?? 0) >= ScrollIntoView.settleMs }

  func scrollBegan() {
    let at = now()
    scrolledMs += scroll?.ms(at) ?? 0
    scroll = Span(began: at)
  }
  func scrollEnded() { scroll?.ended = now() }
  func swipe(opensRound: Bool) {
    swipes += 1
    if opensRound { rounds += 1 }
  }
  /// Whether this call has sent a swipe, at this look or an earlier one: the
  /// screen may still glide from it.
  public var swiped: Bool { swipes > 0 }
  var scrollMs: Int { scrolledMs + (scroll?.ms(now()) ?? 0) }

  /// `seen` is what the last look saw when nothing was touched.
  /// The time past the bound ran out before the press.
  public func ranOut() { timeRanOut = true }

  public func answer(ok: Bool, seen: TapByIdRoute.Seen? = nil, stillMoving: Bool = false,
    failed: TapByIdRoute.Failed? = nil
  ) -> TapByIdRoute.Answer {
    let at = now()
    return TapByIdRoute.Answer(
      ok: ok, lookedMs: looked.ms(at),
      scroll: scroll.map { .init(rounds: rounds, swipes: swipes, ms: scrolledMs + $0.ms(at)) },
      settleMs: settle.map { settledMs + $0.ms(at) }, seen: seen,
      stillMoving: stillMoving, timeRanOut: timeRanOut, failed: failed)
  }
}

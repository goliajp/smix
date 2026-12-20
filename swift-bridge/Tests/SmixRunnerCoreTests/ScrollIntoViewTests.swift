import XCTest

@testable import SmixRunnerCore

final class ScrollIntoViewTests: XCTestCase {
  /// Swipes that each take `swipeTakes` seconds, and an element a touch
  /// reaches after `needs` of them.
  final class Glass {
    var t: TimeInterval = 0
    var swipes = 0
    let needs: Int
    let swipeTakes: TimeInterval
    let views: [String]
    lazy var record = TapByIdRecord(now: { Date(timeIntervalSince1970: 1_000 + self.t) })

    init(needs: Int, swipeTakes: TimeInterval = 0.5, views: [String] = ["outer"]) {
      (self.needs, self.swipeTakes, self.views) = (needs, swipeTakes, views)
    }

    func run(limitMs: Int?) -> Bool {
      ScrollIntoView.run(
        limitMs: limitMs, record: record, reached: { self.swipes >= self.needs },
        views: { self.views },
        towards: { view in
          view == "beside" ? nil : { self.swipes += 1; self.t += self.swipeTakes }
        })
    }

    var scroll: TapByIdRoute.Answer.Scroll? { record.answer(ok: false).scroll }
  }

  func test_itStopsWhenATouchReachesTheElement() {
    let g = Glass(needs: 3)
    XCTAssertTrue(g.run(limitMs: nil))
    XCTAssertEqual(g.scroll, .init(rounds: 3, swipes: 3, ms: 1500))
  }

  func test_withoutALimitTheRoundsEndItAndAreCounted() {
    let g = Glass(needs: .max, views: ["outer", "beside", "inner"])
    XCTAssertFalse(g.run(limitMs: nil))
    XCTAssertEqual(g.scroll, .init(rounds: 8, swipes: 16, ms: 8000))
  }

  func test_noSwipeBeginsAfterTheLimitNotEvenInsideARound() {
    // the third swipe would begin at 1.0 s, in the middle of the first round
    let g = Glass(needs: .max, views: ["a", "b", "c", "d"])
    XCTAssertFalse(g.run(limitMs: 1000))
    XCTAssertEqual(g.scroll, .init(rounds: 1, swipes: 2, ms: 1000))
  }

  func test_aSwipeThatReachesTheElementPastTheLimitStillReachedIt() {
    let g = Glass(needs: 2, swipeTakes: 0.9)
    XCTAssertTrue(g.run(limitMs: 1000))
    XCTAssertEqual(g.scroll, .init(rounds: 2, swipes: 2, ms: 1800))
  }

  func test_withNothingToSwipeItEndsAtOnce() {
    let g = Glass(needs: .max, views: ["beside"])
    XCTAssertFalse(g.run(limitMs: nil))
    XCTAssertEqual(g.scroll, .init(rounds: 0, swipes: 0, ms: 0))
  }

  func test_aTapCutShortStillSaysWhatItHadDone() {
    var t: TimeInterval = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSince1970: 1_000 + t) })
    t = 0.4
    XCTAssertEqual(record.answer(ok: false), .init(ok: false, lookedMs: 400))
    record.lookEnded()
    t = 1
    record.scrollBegan()
    record.swipe(opensRound: true)
    t = 1.7
    // the swipe raised: neither it nor the scroll was seen to end
    XCTAssertEqual(
      record.answer(ok: false),
      .init(ok: false, lookedMs: 400, scroll: .init(rounds: 1, swipes: 1, ms: 700)))
  }

  func test_aSystemClockSetBackDuringTheTapChangesNoLength() {
    var date = Date(timeIntervalSince1970: 1_000)
    var uptimeNs: UInt64 = 5_000_000_000
    let record = TapByIdRecord(
      now: TargetLook.Clock.steadyNow(date: { date }, uptimeNs: { uptimeNs }))
    func pass(_ ms: UInt64) {
      uptimeNs += ms * 1_000_000
      date.addTimeInterval(-3600)
    }
    pass(400)
    record.lookEnded()
    record.scrollBegan()
    pass(700)
    record.scrollEnded()
    record.settleBegan()
    pass(300)
    record.settleEnded()
    XCTAssertEqual(
      record.answer(ok: true),
      .init(ok: true, lookedMs: 400, scroll: .init(rounds: 0, swipes: 0, ms: 700), settleMs: 300))
  }

  func test_theSettleIsSpentAtItsLongest() {
    var t: TimeInterval = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: t) })
    record.settleBegan()
    t = 1.9
    XCTAssertFalse(record.settleSpent)
    t = 2
    XCTAssertTrue(record.settleSpent)
  }

  func test_theSettleIsItsOwnReading() {
    var t: TimeInterval = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSince1970: 1_000 + t) })
    record.lookEnded()
    record.settleBegan()
    t = 0.35
    record.settleEnded()
    t = 3
    XCTAssertEqual(record.answer(ok: true), .init(ok: true, lookedMs: 0, settleMs: 350))
  }
}

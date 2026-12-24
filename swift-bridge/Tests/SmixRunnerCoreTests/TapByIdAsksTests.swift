import XCTest

@testable import SmixRunnerCore

/// Each read of the time between two of a tap by id's asks: when the time
/// runs out in an ask, the next ask is not made.
final class TapByIdAsksTests: XCTestCase {
  /// The time runs out at one second; an ask that `ends` moves the clock there.
  final class Asks {
    var t: TimeInterval = 0
    var asked: [String] = []
    let start = Date(timeIntervalSinceReferenceDate: 0)
    func ranOut() -> Bool { t >= 1 }
    func now() -> Date { start.addingTimeInterval(t) }
    func ask(_ what: String, ends: Bool) {
      asked.append(what)
      if ends { t = 1 }
    }
  }

  private func matches(
    _ a: Asks, _ name: String, count: Int, endsIn: String? = nil, reaching: Int? = nil
  ) -> TapByIdAsks.Matches<Int> {
    TapByIdAsks.Matches(
      exists: { a.ask("\(name).exists", ends: endsIn == "exists"); return count > 0 },
      all: { a.ask("\(name).all", ends: endsIn == "all"); return Array(0..<count) },
      first: { 0 },
      reaches: { i in a.ask("\(name).reaches\(i)", ends: endsIn == "reaches\(i)"); return i == reaching })
  }

  func test_aTimeRunOutAfterExistsAsksForNoMatches() {
    let a = Asks()
    guard case .cut = TapByIdAsks.seen(matches(a, "q", count: 2, endsIn: "exists"), ranOut: a.ranOut) else {
      return XCTFail("not cut")
    }
    XCTAssertEqual(a.asked, ["q.exists"])
  }

  func test_aTimeRunOutWhileTheMatchesAreAskedForAsksNoneWhetherATouchReachesIt() {
    let a = Asks()
    guard case .cut = TapByIdAsks.seen(matches(a, "q", count: 2, endsIn: "all"), ranOut: a.ranOut) else {
      return XCTFail("not cut")
    }
    XCTAssertEqual(a.asked, ["q.exists", "q.all"])
  }

  func test_aTimeRunOutBetweenTwoMatchesAsksNoMore() {
    let a = Asks()
    guard case .cut = TapByIdAsks.seen(matches(a, "q", count: 3, endsIn: "reaches0"), ranOut: a.ranOut) else {
      return XCTFail("not cut")
    }
    XCTAssertEqual(a.asked, ["q.exists", "q.all", "q.reaches0"])
  }

  func test_withTimeLeftTheFirstMatchATouchReachesIsTaken() {
    let a = Asks()
    guard case .element(1) = TapByIdAsks.seen(matches(a, "q", count: 3, reaching: 1), ranOut: a.ranOut) else {
      return XCTFail("not the second")
    }
    XCTAssertEqual(a.asked, ["q.exists", "q.all", "q.reaches0", "q.reaches1"])
  }

  func test_aTimeRunOutAfterNoButtonWasSeenLooksForNothingElse() {
    let a = Asks()
    let saw = TapByIdAsks.look(
      buttons: matches(a, "buttons", count: 0, endsIn: "exists"), any: matches(a, "any", count: 1),
      ranOut: a.ranOut)
    guard case .cut = saw else { return XCTFail("not cut") }
    XCTAssertEqual(a.asked, ["buttons.exists"])
  }

  func test_aLookThatFoundNothingIsReadEvenWhenTheTimeRanOutInItsLastAsk() {
    let a = Asks()
    let saw = TapByIdAsks.look(
      buttons: matches(a, "buttons", count: 0), any: matches(a, "any", count: 0, endsIn: "exists"),
      ranOut: a.ranOut)
    guard case .nothing = saw else { return XCTFail("not nothing") }
  }

  private func reach(_ a: Asks, endsIn: String) -> TargetLook.Reach<String> {
    TapByIdAsks.reach(
      "found", canSwipe: true, ranOut: a.ranOut, swiped: { true },
      hittable: { _ in a.ask("hittable", ends: endsIn == "hittable"); return false },
      scroll: { a.ask("scroll", ends: endsIn == "scroll"); return (endsIn != "scroll", "current") },
      settle: { _ in a.ask("settle", ends: endsIn == "settle"); return .ended })
  }

  func test_aTimeRunOutInTheFirstHitTestSwipesNothing() {
    let a = Asks()
    guard case .ranOut = reach(a, endsIn: "hittable") else { return XCTFail("not ran out") }
    XCTAssertEqual(a.asked, ["hittable"])
  }

  func test_swipesThatRanOutOfTimeAreARunOutAndNotANotYet() {
    let a = Asks()
    guard case .ranOut = reach(a, endsIn: "scroll") else { return XCTFail("not ran out") }
    XCTAssertEqual(a.asked, ["hittable", "scroll"])
  }

  func test_aTimeRunOutInTheSettleIsARunOut() {
    let a = Asks()
    guard case .ranOut = reach(a, endsIn: "settle") else { return XCTFail("not ran out") }
    XCTAssertEqual(a.asked, ["hittable", "scroll", "settle"])
  }

  func test_aTimeRunOutReadingTheFrameAsksForNoScrollView() {
    let a = Asks()
    let views = TapByIdAsks.views(
      ranOut: a.ranOut, frame: { a.ask("frame", ends: true) }, views: { a.ask("views", ends: false); return [1] })
    XCTAssertEqual(views, [])
    XCTAssertEqual(a.asked, ["frame"])
  }

  func test_aTimeRunOutAskingWhetherAViewIsThereAsksNotWhereItIs() {
    let a = Asks()
    let way: Int? = TapByIdAsks.towards(
      "view", ranOut: a.ranOut, exists: { _ in a.ask("exists", ends: true); return true },
      way: { _ in a.ask("frame", ends: false); return 1 })
    XCTAssertNil(way)
    XCTAssertEqual(a.asked, ["exists"])
  }

  private func settle(_ a: Asks, endsIn: String) {
    let record = TapByIdRecord(now: { a.now() })
    record.settleBegan()
    var reads = 0.0
    _ = TapByIdAsks.settle(
      record: record, ranOut: a.ranOut, pause: { a.ask("pause", ends: endsIn == "pause") },
      middle: {
        reads += 1
        a.ask("middle", ends: endsIn == "middle")
        return (reads * 10, 0)
      })
  }

  func test_aTimeRunOutInThePauseReadsTheElementNoMore() {
    let a = Asks()
    settle(a, endsIn: "pause")
    XCTAssertEqual(a.asked, ["pause"])
  }

  func test_aTimeRunOutReadingTheElementPausesNoMore() {
    let a = Asks()
    settle(a, endsIn: "middle")
    XCTAssertEqual(a.asked, ["pause", "middle"])
  }

  /// `ScrollIntoView.run` with the time running out in the ask `endsIn`.
  private func scroll(_ a: Asks, endsIn: String, ways: [Bool] = [true]) -> Bool {
    ScrollIntoView.run(
      record: TapByIdRecord(now: { a.now() }), ranOut: a.ranOut,
      reached: { a.ask("reached", ends: endsIn == "reached"); return false },
      views: { a.ask("views", ends: endsIn == "views"); return Array(ways.indices) },
      towards: { i in
        a.ask("towards\(i)", ends: endsIn == "towards\(i)")
        return ways[i] ? { a.ask("swipe", ends: endsIn == "swipe") } : nil
      })
  }

  func test_scrollingBegunWithTheTimeRunOutAsksNothing() {
    let a = Asks()
    a.t = 1
    XCTAssertFalse(scroll(a, endsIn: ""))
    XCTAssertEqual(a.asked, [])
  }

  func test_aTimeRunOutInTheFirstHitTestAsksForNoView() {
    let a = Asks()
    XCTAssertFalse(scroll(a, endsIn: "reached"))
    XCTAssertEqual(a.asked, ["reached"])
  }

  func test_aTimeRunOutAskingForTheViewsAsksNoneOfThem() {
    let a = Asks()
    XCTAssertFalse(scroll(a, endsIn: "views"))
    XCTAssertEqual(a.asked, ["reached", "views"])
  }

  func test_aTimeRunOutInWhichWayAViewIsSwipedSendsNoSwipe() {
    let a = Asks()
    XCTAssertFalse(scroll(a, endsIn: "towards0"))
    XCTAssertEqual(a.asked, ["reached", "views", "towards0"])
  }

  func test_aTimeRunOutInASwipeAsksNotWhetherItReached() {
    let a = Asks()
    XCTAssertFalse(scroll(a, endsIn: "swipe"))
    XCTAssertEqual(a.asked, ["reached", "views", "towards0", "swipe"])
  }

  func test_aTimeRunOutInTheLastViewThatNeedsNoSwipeAsksNoMore() {
    let a = Asks()
    XCTAssertFalse(scroll(a, endsIn: "towards0", ways: [false]))
    XCTAssertEqual(a.asked, ["reached", "views", "towards0"])
  }
}

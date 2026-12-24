import XCTest

@testable import SmixRunnerCore

/// A tap by id that swiped touches nothing until the glide its swipes left
/// has ended, at whichever look the element becomes reachable: a touch on a
/// gliding scroll view only stops it.
final class TapWaitsOutItsGlideTests: XCTestCase {
  /// One scroll view whose target glides into view and comes to rest.
  /// `hittable` says for a time whether a touch reaches the target, `middle`
  /// where it is; each swipe takes half a second and never reaches it itself.
  final class Screen {
    var t: TimeInterval = 0
    var asked: [String] = []
    var scrolls = true
    var hittable: (TimeInterval) -> Bool = { _ in true }
    var middle: (TimeInterval) -> (x: Double, y: Double)? = { _ in (0, 0) }
    var pastBoundMs: Int?
    let start = Date(timeIntervalSinceReferenceDate: 0)
    lazy var record = TapByIdRecord(now: { self.now() })

    func now() -> Date { start.addingTimeInterval(t) }

    func tap(boundMs: Int) -> TargetLook.Ending<String> {
      let pastBound = pastBoundMs.map {
        PastBound(start: start, boundMs: boundMs, pastBoundMs: $0, now: { self.now() })
      }
      let ranOut = { pastBound?.ranOut == true }
      return TargetLook.run(
        "/tap-by-id", boundMs: boundMs, clock: .init(now: { self.now() }, pause: { self.t += $0 }),
        log: { _ in }, pastBound: pastBound,
        look: { self.asked.append("look"); return .preferred("target") },
        reach: { found in
          TapByIdAsks.reach(
            found, canSwipe: true, ranOut: ranOut, swiped: { self.record.swiped },
            hittable: { _ in self.hittable(self.t) },
            scroll: {
              let reached = ScrollIntoView.run(
                record: self.record, ranOut: ranOut, reached: { self.hittable(self.t) },
                views: { ["view"] },
                towards: { _ in self.scrolls ? { self.asked.append("swipe"); self.t += 0.5 } : nil })
              return (reached, found)
            },
            settle: { _ in
              self.asked.append("settle")
              self.record.settleBegan()
              defer { self.record.settleEnded() }
              return TapByIdAsks.settle(
                record: self.record, ranOut: ranOut, pause: { self.t += 0.1 },
                middle: { self.middle(self.t) })
            })
        })
    }

    var settleMs: Int? { record.answer(ok: true).settleMs }
  }

  private func reached(_ ending: TargetLook.Ending<String>, line: UInt = #line) {
    guard case .reached = ending else { return XCTFail("\(ending)", line: line) }
  }

  private func unreachable(_ ending: TargetLook.Ending<String>, line: UInt = #line) {
    guard case .sawUnreachable = ending else { return XCTFail("\(ending)", line: line) }
  }

  func test_aTargetTheGlideBroughtAtALaterLookIsTouchedOnlyOnceItIsStill() {
    let s = Screen()
    // eight rounds end at 4.0 s; the glide goes on to 5.0 s and brings the
    // target under a touch at 4.15 s, which the third look sees
    s.hittable = { $0 >= 4.15 }
    s.middle = { (200, 400 + max(0, 5.0 - $0) * 300) }
    reached(s.tap(boundMs: 5000))
    XCTAssertEqual(s.asked.filter { $0 != "swipe" }, ["look", "look", "look", "settle"])
    XCTAssertGreaterThanOrEqual(s.t, 5.0)
    XCTAssertNotNil(s.settleMs)
  }

  func test_aCallThatSwipedNothingTouchesAReachableTargetAtOnce() {
    let s = Screen()
    s.scrolls = false
    s.hittable = { $0 >= 0.15 }
    s.middle = { ($0 * 100, 0) }
    reached(s.tap(boundMs: 5000))
    XCTAssertEqual(s.asked, ["look", "look", "look"])
    XCTAssertNil(s.settleMs)
    XCTAssertEqual(s.t, 0.2, accuracy: 0.001)
  }

  func test_aCallThatSwipedNothingTouchesATargetThatKeepsMovingAsItDidBefore() {
    let s = Screen()
    s.scrolls = false
    var asks = 0
    // covered at the first hit test and free at the next
    s.hittable = { _ in asks += 1; return asks > 1 }
    s.middle = { ($0 * 100, 0) }
    reached(s.tap(boundMs: 0))
    XCTAssertEqual(s.asked, ["look", "settle"])
    XCTAssertEqual(s.settleMs, 2000)
  }

  func test_aCallThatSwipedNothingWaitsNoLongerForASlideUp() {
    let s = Screen()
    s.scrolls = false
    var asks = 0
    s.hittable = { _ in asks += 1; return asks > 1 }
    s.middle = { (0.3 * $0, $0 * 100) }
    reached(s.tap(boundMs: 0))
    XCTAssertEqual(s.settleMs, 300)
  }

  func test_aCallThatSwipedNothingWaitsNoLongerWhereTheReadsAreSlow() {
    let s = Screen()
    s.scrolls = false
    var asks = 0
    s.hittable = { _ in asks += 1; return asks > 1 }
    s.middle = { _ in s.t += 0.95; return (0, 0) }
    reached(s.tap(boundMs: 0))
    XCTAssertEqual(s.settleMs, 2100)
  }

  func test_aStillTargetIsTouchedHoweverSlowItsReadsAre() {
    let s = Screen()
    s.hittable = { $0 >= 0.5 }
    s.middle = { _ in s.t += 2.5; return (200, 300) }
    reached(s.tap(boundMs: 0))
    XCTAssertEqual(s.asked, ["look", "swipe", "settle"])
  }

  func test_aTargetStillGlidingAfterOneWaitIsWaitedForAgainAndTheWaitsAreAddedUp() {
    let s = Screen()
    s.hittable = { $0 >= 0.5 }
    s.middle = { (200, max(0, 4.0 - $0) * 300) }
    reached(s.tap(boundMs: 5000))
    XCTAssertEqual(s.asked, ["look", "swipe", "settle", "look", "settle"])
    XCTAssertGreaterThanOrEqual(s.t, 4.0)
    XCTAssertGreaterThan(s.settleMs ?? 0, ScrollIntoView.settleMs)
  }

  func test_aTargetStillGlidingWhenTheLooksEndIsNotTouched() {
    let s = Screen()
    s.hittable = { $0 >= 0.5 }
    s.middle = { (200, $0 * 300) }
    let ending = s.tap(boundMs: 1000)
    guard case .sawMoving = ending else { return XCTFail("\(ending)") }
  }

  func test_theTimePastTheBoundRunningOutInTheGlideIsARunOut() {
    let s = Screen()
    s.pastBoundMs = 1000
    s.hittable = { $0 >= 0.5 }
    s.middle = { (200, $0 * 300) }
    guard case .ranOut(.element) = s.tap(boundMs: 0) else { return XCTFail("not ran out") }
  }

  func test_aTargetTheGlideCarriedPastIsSwipedBackAndNotTouchedWhereItWas() {
    let s = Screen()
    // under a touch from 0.5 s, gone past at 0.8 s, back after the next swipe
    s.hittable = { t in (0.5..<0.8).contains(t) || s.asked.filter { $0 == "swipe" }.count > 1 }
    s.middle = { (200, min($0, 1.0) * 300) }
    reached(s.tap(boundMs: 5000))
    XCTAssertEqual(s.asked, ["look", "swipe", "settle", "look", "swipe", "settle"])
  }

  func test_aTargetThatCannotBeReadIsNotTakenForStill() {
    let s = Screen()
    s.hittable = { $0 >= 0.5 }
    s.middle = { _ in nil }
    unreachable(s.tap(boundMs: 0))
  }

  /// What the route answers for a tap that ended this way, nothing pressed.
  private func body(_ s: Screen, boundMs: Int) async throws -> String {
    let answer = await TapByIdFlow.finish(
      s.tap(boundMs: boundMs), record: s.record, pastBound: nil,
      point: { (_: String) -> Int? in 1 }, layout: { () -> Int? in 1 },
      press: { _, _ in XCTFail("pressed"); return true })
    return String(decoding: try await TapByIdRoute.response(answer).bodyData, as: UTF8.self)
  }

  func test_theAnswerSaysATargetWasStillMovingAndOnlyWhenItWasReadMoving() async throws {
    let moving = Screen()
    moving.hittable = { $0 >= 0.5 }
    moving.middle = { (200, $0 * 300) }
    let said = try await body(moving, boundMs: 1000)
    XCTAssertTrue(said.hasSuffix(#","seen":"not-hittable","stillMoving":true}"#), said)

    let outOfReach = Screen()
    outOfReach.hittable = { _ in false }
    let unread = Screen()
    unread.hittable = { $0 >= 0.5 }
    unread.middle = { _ in nil }
    let carriedPast = Screen()
    carriedPast.hittable = { (0.5..<0.8).contains($0) }
    carriedPast.middle = { (200, min($0, 0.9) * 300) }
    for (name, screen) in [("out of reach", outOfReach), ("unread", unread), ("carried past", carriedPast)] {
      let said = try await body(screen, boundMs: 0)
      XCTAssertTrue(said.hasSuffix(#","seen":"not-hittable"}"#), "\(name): \(said)")
    }
  }

  private func still(_ middle: @escaping (TimeInterval) -> (x: Double, y: Double)?) -> Int? {
    let s = Screen()
    s.record.scrollBegan()
    s.record.swipe(opensRound: true)
    s.record.scrollEnded()
    s.record.settleBegan()
    let glide = TapByIdAsks.settle(
      record: s.record, ranOut: { false }, pause: { s.t += 0.1 }, middle: { middle(s.t) })
    s.record.settleEnded()
    return glide == .ended ? s.settleMs : nil
  }

  func test_aGlideUpOrDownIsWaitedForAsOneToTheSideIs() {
    XCTAssertEqual(still { _ in (5, 5) }, 300)
    XCTAssertEqual(still { (max(0, 1 - $0) * 300, 5) }, still { (5, max(0, 1 - $0) * 300) })
    XCTAssertGreaterThanOrEqual(still { (5, max(0, 1 - $0) * 300) } ?? 0, 1200)
  }

  func test_aGlideOfAPixelBetweenTwoReadsIsStillAGlide() {
    XCTAssertNil(still { (5, ($0 * 10).rounded() / 3) })
  }
}

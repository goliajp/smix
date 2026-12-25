import XCTest

@testable import SmixRunnerCore

/// Past its bound a tap by id goes on for `PastBound.pastBoundMs` at most,
/// and past that nothing is asked or pressed.
final class PastBoundTests: XCTestCase {
  /// A clock that moves only when an ask or a pause moves it.
  final class Steps {
    let start = Date(timeIntervalSinceReferenceDate: 0)
    var t: TimeInterval = 0
    var asked: [String] = []
    var pressed = 0
    func now() -> Date { start.addingTimeInterval(t) }
    func ask(_ what: String, takes: TimeInterval) {
      asked.append(what)
      t += takes
    }
    var clock: TargetLook.Clock { .init(now: { self.now() }, pause: { self.t += $0 }) }
    func pastBound(_ boundMs: Int) -> PastBound {
      PastBound(start: now(), boundMs: boundMs, now: { self.now() })
    }

    func finish(
      _ ending: TargetLook.Ending<String>, boundMs: Int = 0,
      pointTakes: TimeInterval = 1, layoutTakes: TimeInterval = 1
    ) async -> TapByIdRoute.Answer {
      let pastBound = pastBound(boundMs)
      return await TapByIdFlow.finish(
        ending, record: TapByIdRecord(now: { self.now() }), pastBound: pastBound,
        point: { (_: String) -> Int? in self.ask("point", takes: pointTakes); return 1 },
        layout: { () -> Int? in self.ask("layout", takes: layoutTakes); return 1 },
        press: { _, _ in self.pressed += 1; return true })
    }
  }

  func test_withTimeLeftTheElementIsPressed() async {
    let s = Steps()
    let answer = await s.finish(.reached("arrive-press"))
    XCTAssertEqual(s.pressed, 1)
    XCTAssertEqual(answer.ok, true)
    XCTAssertFalse(answer.timeRanOut)
  }

  func test_timeThatRunsOutInTheSnapshotAsksAndPressesNothingMore() async {
    let s = Steps()
    let answer = await s.finish(.reached("arrive-press"), pointTakes: 20)
    XCTAssertEqual(s.asked, ["point"])
    XCTAssertEqual(s.pressed, 0)
    XCTAssertEqual(answer.ok, false)
    XCTAssertEqual(answer.seen, .notHittable)
    XCTAssertTrue(answer.timeRanOut)
  }

  func test_timeThatRunsOutInTheLastReadBeforeThePressPressesNothing() async {
    let s = Steps()
    let answer = await s.finish(.reached("arrive-press"), layoutTakes: 20)
    XCTAssertEqual(s.asked, ["point", "layout"])
    XCTAssertEqual(s.pressed, 0)
    XCTAssertTrue(answer.timeRanOut)
    XCTAssertEqual(answer.seen, .notHittable)
  }

  func test_aLookThatEndedWithTheTimeRunOutAsksAndPressesNothing() async {
    let s = Steps()
    let pastBound = s.pastBound(0)
    s.t = 30
    let answer = await TapByIdFlow.finish(
      TargetLook.Ending<String>.reached("x"), record: TapByIdRecord(now: { s.now() }),
      pastBound: pastBound,
      point: { (_: String) -> Int? in s.ask("point", takes: 0); return 1 },
      layout: { () -> Int? in s.ask("layout", takes: 0); return 1 },
      press: { _, _ in s.pressed += 1; return true })
    XCTAssertEqual(s.asked, [])
    XCTAssertEqual(s.pressed, 0)
    XCTAssertTrue(answer.timeRanOut)
    XCTAssertEqual(answer.seen, .notHittable)
  }

  func test_aPressThatWasSentIsNotCut() async {
    let s = Steps()
    let pastBound = s.pastBound(0)
    let answer = await TapByIdFlow.finish(
      TargetLook.Ending<String>.reached("x"), record: TapByIdRecord(now: { s.now() }),
      pastBound: pastBound, point: { _ in 1 }, layout: { 1 },
      press: { _, _ in s.t += 60; s.pressed += 1; return true })
    XCTAssertEqual(s.pressed, 1)
    XCTAssertEqual(answer.ok, true)
    XCTAssertFalse(answer.timeRanOut)
  }

  func test_whatTheRunnerFailedAtIsSaidAndNothingIsSaidToBeSeen() async {
    typealias Ending = TargetLook.Ending<String>
    let cases: [(Ending, Int?, Int?, Bool, TapByIdRoute.Failed?)] = [
      (.raised, 1, 1, true, .look),
      (.reached("x"), nil, 1, true, .place),
      (.reached("x"), 1, nil, true, .place),
      (.reached("x"), 1, 1, false, .press),
      (.reached("x"), 1, 1, true, nil),
      (.sawNothing, 1, 1, true, nil),
    ]
    for (ending, point, layout, pressed, failed) in cases {
      let answer = await TapByIdFlow.finish(
        ending, record: TapByIdRecord(), pastBound: nil,
        point: { (_: String) -> Int? in point }, layout: { layout }, press: { _, _ in pressed })
      XCTAssertEqual(answer.failed, failed)
      XCTAssertEqual(answer.ok, failed == nil && ending.isReached)
      if failed != nil { XCTAssertNil(answer.seen) }
    }
  }

  func test_lookingThatRanOutAnswersWhatTheLastReadLookSaw() async {
    for (last, seen) in [
      (TargetLook.LastRead.nothing, TapByIdRoute.Seen.nothing),
      (.element, .notHittable),
      (.none, nil),
    ] {
      let s = Steps()
      let answer = await s.finish(.ranOut(last))
      XCTAssertEqual(answer.seen, seen, "\(last)")
      XCTAssertTrue(answer.timeRanOut, "\(last)")
      XCTAssertEqual(s.asked, [], "\(last)")
      XCTAssertEqual(s.pressed, 0, "\(last)")
    }
  }

  func test_noLookOrTryBeginsOnceTheTimePastTheBoundRanOut() {
    // the try of the last look raises at 16.1 s, past 1 + 14.098 s: the one
    // more look a raise is owed is not made
    let s = Steps()
    var tries = 0
    let ending: TargetLook.Ending<String> = TargetLook.run(
      "x", boundMs: 1000, clock: s.clock, log: { _ in }, pastBound: s.pastBound(1000),
      look: { s.ask("look", takes: 0); return .preferred("arrive-press") },
      reach: { (_: String) -> TargetLook.Reach<String> in
        tries += 1
        s.t += 8
        return tries == 2 ? .raised : .notYet
      })
    guard case .ranOut(.element) = ending else { return XCTFail("\(ending)") }
    XCTAssertEqual(tries, 2)
    XCTAssertEqual(s.asked.count, 2)
  }

  func test_aLookThatRanPastTheLimitIsNotTried() {
    let s = Steps()
    var tries = 0
    let ending: TargetLook.Ending<String> = TargetLook.run(
      "x", boundMs: 0, clock: s.clock, log: { _ in }, pastBound: s.pastBound(0),
      look: { s.ask("look", takes: 20); return .preferred("arrive-press") },
      reach: { (_: String) -> TargetLook.Reach<String> in tries += 1; return .notYet })
    guard case .ranOut(.element) = ending else { return XCTFail("\(ending)") }
    XCTAssertEqual(tries, 0)
  }

  func test_aLookCutBetweenItsAsksAnswersTheLookBefore() {
    let s = Steps()
    var looks = 0
    let ending: TargetLook.Ending<String> = TargetLook.run(
      "x", boundMs: 20_000, clock: s.clock, log: { _ in }, pastBound: s.pastBound(20_000),
      look: { () -> TargetLook.Saw<String> in
        looks += 1
        s.t += 20
        return looks == 1 ? .nothing : .cut
      },
      reach: { (_: String) -> TargetLook.Reach<String> in .notYet })
    // the second look, begun past the bound, is cut between its asks
    guard case .ranOut(.nothing) = ending else { return XCTFail("\(ending)") }
    XCTAssertEqual(looks, 2)
  }

  func test_swipingStopsOnceTheTimeRanOut() {
    var t: TimeInterval = 0
    var swipes = 0
    var askedAfter = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: t) })
    let reached = ScrollIntoView.run(
      record: record, ranOut: { t >= 1 },
      reached: { if t >= 1 { askedAfter += 1 }; return false }, views: { ["a", "b"] },
      towards: { _ in { swipes += 1; t += 0.6 } })
    XCTAssertFalse(reached)
    XCTAssertEqual(swipes, 2)
    XCTAssertEqual(askedAfter, 0)
  }

  func test_theAnswerSaysTheTimeRanOut() async throws {
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: 0) })
    record.ranOut()
    let body = try await TapByIdRoute.response(record.answer(ok: false, seen: .notHittable)).bodyData
    XCTAssertTrue(
      String(decoding: body, as: UTF8.self).hasSuffix(#","seen":"not-hittable","timeRanOut":true}"#))
    let plain = try await TapByIdRoute.response(TapByIdRecord().answer(ok: false)).bodyData
    XCTAssertFalse(String(decoding: plain, as: UTF8.self).contains("timeRanOut"))
  }
}

extension TargetLook.Ending {
  fileprivate var isReached: Bool {
    if case .reached = self { return true }
    return false
  }
}

import XCTest

@testable import SmixRunnerCore

/// A target found and not yet hittable is a "not yet" within the bound.
final class TargetReachTests: XCTestCase {
  /// A button there from the start that a touch reaches from `hittableFrom`.
  final class Arriving {
    let start = Date(timeIntervalSinceReferenceDate: 0)
    var t: TimeInterval = 0
    let hittableFrom: TimeInterval
    var lookAt: [TimeInterval] = []
    var tries: [TimeInterval] = []
    var touched = 0
    /// the looks, counted from 1, XCUITest raises out of
    var raises: Set<Int> = []
    /// the tries, counted from 1, XCUITest raises out of
    var triesRaise: Set<Int> = []
    var present = true

    init(hittableFrom: TimeInterval) { self.hittableFrom = hittableFrom }

    func run(_ boundMs: Int) -> TargetLook.Ending<String> {
      TargetLook.run(
        "x", boundMs: boundMs,
        clock: .init(now: { self.start.addingTimeInterval(self.t) }, pause: { self.t += $0 }),
        log: { _ in },
        look: { () -> TargetLook.Saw<String> in
          self.lookAt.append((self.t * 1000).rounded() / 1000)
          if self.raises.contains(self.lookAt.count) { return .raised }
          return self.present ? .preferred("arrive-press") : .nothing
        },
        reach: { (found: String) -> TargetLook.Reach<String> in
          self.tries.append(self.t)
          self.t += 0.05
          if self.triesRaise.contains(self.tries.count) { return .raised }
          guard self.t >= self.hittableFrom else { return .notYet }
          self.touched += 1
          return .reached(found)
        })
    }
  }

  func test_aTargetThatBecomesHittableWithinTheBoundIsTouchedOnce() {
    let a = Arriving(hittableFrom: 1.5)
    guard case .reached("arrive-press") = a.run(5000) else { return XCTFail("not reached") }
    XCTAssertEqual(a.touched, 1)
    XCTAssertGreaterThan(a.tries.count, 1)
    XCTAssertLessThan(a.lookAt.last ?? .infinity, 1.7)
  }

  func test_aTargetNeverHittableEndsNotHittableAfterATryBegunAtTheBound() throws {
    let a = Arriving(hittableFrom: .infinity)
    guard case .sawUnreachable = a.run(2000) else { return XCTFail("not unreachable") }
    XCTAssertEqual(a.touched, 0)
    XCTAssertGreaterThanOrEqual(try XCTUnwrap(a.lookAt.last), 2)
    XCTAssertLessThan(try XCTUnwrap(a.lookAt.dropLast().last), 2)
    XCTAssertEqual(a.lookAt.count, a.tries.count)
  }

  func test_aBoundOfZeroIsOneTry() {
    let a = Arriving(hittableFrom: .infinity)
    guard case .sawUnreachable = a.run(0) else { return XCTFail("not unreachable") }
    XCTAssertEqual(a.lookAt, [0])
    XCTAssertEqual(a.tries.count, 1)
  }

  func test_nothingThereEndsAsNothingSeen() {
    let a = Arriving(hittableFrom: 0)
    a.present = false
    guard case .sawNothing = a.run(300) else { return XCTFail("not nothing") }
    XCTAssertTrue(a.tries.isEmpty)
  }

  func test_aLastLookThatRaisedNeverReadsAsNothing() {
    let a = Arriving(hittableFrom: 0)
    a.present = false
    a.raises = Set(1...900)
    guard case .raised = a.run(0) else { return XCTFail("not raised") }
    XCTAssertEqual(a.lookAt.count, 2)
  }

  func test_aTryThatRaisedAtTheLastIsFollowedByOneMore() {
    let a = Arriving(hittableFrom: 0)
    a.triesRaise = [1]
    guard case .reached = a.run(0) else { return XCTFail("not reached") }
    XCTAssertEqual(a.tries.count, 2)

    let always = Arriving(hittableFrom: 0)
    always.triesRaise = Set(1...900)
    guard case .raised = always.run(0) else { return XCTFail("not raised") }
    XCTAssertEqual(always.tries.count, 2)
  }

  func test_theAnswerSaysWhatTheLastLookSaw() async throws {
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: 0) })
    for (seen, word) in [(TapByIdRoute.Seen.notHittable, #","seen":"not-hittable""#), (.nothing, #","seen":"nothing""#)] {
      let body = try await TapByIdRoute.response(record.answer(ok: false, seen: seen)).bodyData
      XCTAssertTrue(String(decoding: body, as: UTF8.self).hasSuffix(word + "}"))
    }
    let raised = try await TapByIdRoute.response(record.answer(ok: false)).bodyData
    XCTAssertFalse(String(decoding: raised, as: UTF8.self).contains("seen"))
  }

  func test_theScrollTimeIsCountedOverEveryTry() {
    var t: TimeInterval = 0
    var swipes = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: t) })
    for _ in 0..<2 {
      _ = ScrollIntoView.run(
        limitMs: 1000, record: record, reached: { false }, views: { ["v"] },
        towards: { _ in { swipes += 1; t += 0.4 } })
      t += 1
    }
    // the swipes begun at 0, 0.4 and 0.8 s; the second try begins past the limit
    XCTAssertEqual(swipes, 3)
    XCTAssertEqual(record.answer(ok: false).scroll, .init(rounds: 3, swipes: 3, ms: 1200))
  }

  func test_scrollingIsCountedOverEveryTry() {
    var t: TimeInterval = 0
    let record = TapByIdRecord(now: { Date(timeIntervalSinceReferenceDate: t) })
    for _ in 0..<2 {
      _ = ScrollIntoView.run(
        record: record, reached: { false }, views: { ["v"] },
        towards: { _ in { t += 0.5 } })
      t += 1
    }
    XCTAssertEqual(record.answer(ok: false).scroll, .init(rounds: 8, swipes: 8, ms: 4000))
  }
}

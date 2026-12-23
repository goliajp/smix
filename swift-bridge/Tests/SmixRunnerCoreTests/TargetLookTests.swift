import XCTest

@testable import SmixRunnerCore

/// The look loop on a clock that moves only when a look or a pause moves it.
final class TargetLookTests: XCTestCase {
  /// A screen whose elements come at set times.
  final class Screen {
    let start = Date(timeIntervalSinceReferenceDate: 0)
    var t: TimeInterval = 0
    /// name, when it is there from and until
    var buttons: [(name: String, from: Double, to: Double)] = []
    var others: [(name: String, from: Double, to: Double)] = []
    var lookTakes: TimeInterval = 0
    /// the looks, counted from 1, XCUITest raises out of
    var raises: Set<Int> = []
    var lookAt: [TimeInterval] = []
    var lines: [String] = []

    /// A look sees the screen as it is when the look begins.
    func look() -> TargetLook.Saw<String> {
      let at = t
      if lookAt.count == 1_000 {
        XCTFail("a thousand looks and none was the last")
        return .preferred("stuck")
      }
      lookAt.append((at * 1000).rounded() / 1000)
      t += lookTakes
      if raises.contains(lookAt.count) { return .raised }
      if let b = here(buttons, at) { return .preferred(b) }
      if let o = here(others, at) { return .other(o) }
      return .nothing
    }

    func here(_ all: [(name: String, from: Double, to: Double)], _ at: Double) -> String? {
      all.first { $0.from <= at + 1e-9 && at < $0.to }?.name
    }

    func run(_ boundMs: Int) -> String? {
      TargetLook.run(
        "x", boundMs: boundMs,
        clock: .init(now: { self.start.addingTimeInterval(self.t) }, pause: { self.t += $0 }),
        log: { self.lines.append($0) }, look: look)
    }
  }

  private func screen(
    buttons: [(String, Double, Double)] = [], others: [(String, Double, Double)] = [],
    lookTakes: TimeInterval = 0
  ) -> Screen {
    let s = Screen()
    s.buttons = buttons
    s.others = others
    s.lookTakes = lookTakes
    return s
  }

  func test_aBoundOfZeroIsOneLook() {
    let nothing = screen()
    XCTAssertNil(nothing.run(0))
    XCTAssertEqual(nothing.lookAt, [0])

    let container = screen(others: [("container", 0, .infinity)])
    XCTAssertEqual(container.run(0), "container")
    XCTAssertEqual(container.lookAt, [0])
  }

  func test_aLookBegunBeforeTheBoundIsFollowedByOneMore() {
    // begun at 4.9 s, back at 5.2 s: not the last word
    let s = screen(lookTakes: 0.3)
    var first = true
    let start = s.start
    let found: String? = TargetLook.run(
      "x", boundMs: 5000,
      clock: .init(now: { start.addingTimeInterval(s.t) }, pause: { s.t += $0 }), log: { _ in },
      look: {
        if first { first = false; s.lookAt.append(0); s.t = 4.8; return .nothing }
        return s.look()
      })
    XCTAssertNil(found)
    XCTAssertEqual(s.lookAt.count, 3, "\(s.lookAt)")
    XCTAssertEqual(s.lookAt[1], 4.9)
    XCTAssertGreaterThanOrEqual(s.lookAt[2], 5.2)
  }

  func test_whatComesBetweenALookBegunBeforeTheBoundAndItsReturnIsTaken() {
    let s = screen(buttons: [("button", 0.2, .infinity)], lookTakes: 0.5)
    XCTAssertEqual(s.run(300), "button")
    XCTAssertEqual(s.lookAt.count, 2)
  }

  func test_aMatchThatIsNotAButtonIsTakenAfterTwoSecondsAsTheOnlyOne() {
    let s = screen(others: [("container", 0.5, .infinity)])
    XCTAssertEqual(s.run(5000), "container")
    // two seconds from when it was first seen, not from when the looking began
    XCTAssertGreaterThanOrEqual(s.lookAt.last!, 2.5)
    XCTAssertLessThan(s.lookAt.last!, 2.75)
  }

  func test_aMatchThatIsNotAButtonIsTakenAtTheLastLookOfAShortBound() {
    let s = screen(others: [("container", 0, .infinity)])
    XCTAssertEqual(s.run(700), "container")
    XCTAssertGreaterThanOrEqual(s.lookAt.last!, 0.7)
    XCTAssertLessThan(s.lookAt.last!, 0.85)
  }

  func test_aButtonThatComesAfterItsContainerIsTaken() {
    let s = screen(buttons: [("button", 1.5, .infinity)], others: [("container", 0, .infinity)])
    XCTAssertEqual(s.run(5000), "button")
    XCTAssertGreaterThanOrEqual(s.lookAt.last!, 1.5)
    XCTAssertLessThan(s.lookAt.last!, 1.65)
  }

  func test_aButtonThatComesAtTheThirdLookIsTakenThere() {
    let s = screen(buttons: [("button", 0.2, .infinity)], others: [("container", 0, .infinity)])
    XCTAssertEqual(s.run(5000), "button")
    XCTAssertEqual(s.lookAt.count, 3)
  }

  func test_theTwoSecondsBeginAgainWhenTheOnlyMatchWentAway() {
    let s = screen(others: [("first", 0, 1.5), ("second", 2.5, .infinity)])
    XCTAssertEqual(s.run(9000), "second")
    XCTAssertGreaterThanOrEqual(s.lookAt.last!, 4.5)
  }

  func test_aLookThatRaisedIsNotTheLastWord() {
    for bound in [0, 300] {
      let s = screen(others: [("container", 0, .infinity)])
      // the one look of a bound of zero, or the first begun after the bound
      let whole = screen(others: [("container", 0, .infinity)])
      _ = whole.run(bound)
      s.raises = [whole.lookAt.count]
      XCTAssertEqual(s.run(bound), "container", "\(bound)")
      XCTAssertEqual(s.lookAt.count, whole.lookAt.count + 1, "\(bound)")
      XCTAssertTrue(s.lines.contains { $0.hasSuffix("saw=raised") }, "\(bound)")
    }
  }

  func test_looksThatGoOnRaisingEndAfterOneMore() {
    let s = screen(others: [("container", 0, .infinity)])
    s.raises = Set(1...900)
    XCTAssertNil(s.run(0))
    XCTAssertEqual(s.lookAt.count, 2)
  }

  func test_aLookThatRaisedInTheMiddleLeavesTheTwoSecondsRunning() {
    let s = screen(others: [("container", 0, .infinity)])
    s.raises = [10]
    XCTAssertEqual(s.run(9000), "container")
    XCTAssertLessThan(s.lookAt.last!, 2.15)
  }

  func test_everyLookIsLogged() {
    let s = screen(buttons: [("button", 0.1, .infinity)], lookTakes: 0.05)
    XCTAssertEqual(s.run(5000), "button")
    XCTAssertEqual(s.lines, [
      "look x boundMs=5000 n=1 at=978307200000 sinceMs=0 tookMs=50 saw=nothing",
      "look x boundMs=5000 n=2 at=978307200150 sinceMs=150 tookMs=50 saw=preferred",
    ])
  }

  func test_amongSeveralTheFirstATouchReachesIsPicked() {
    XCTAssertEqual(TargetLook.pick(["a", "b", "c"], reaches: { $0 != "a" }), "b")
    XCTAssertEqual(TargetLook.pick(["a", "b"], reaches: { _ in false }), "a")
    XCTAssertNil(TargetLook.pick([String](), reaches: { _ in true }))
    XCTAssertEqual(
      TargetLook.pick(["a"], reaches: { _ in XCTFail("one match is not asked about"); return false }), "a")
  }
}

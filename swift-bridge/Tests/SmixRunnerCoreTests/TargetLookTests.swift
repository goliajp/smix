import XCTest

@testable import SmixRunnerCore

/// The look loop on a clock that moves only when a look, a pause or a wait
/// moves it.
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
    /// every wait ends at once and finds nothing
    var appIsGone = false
    var lookAt: [TimeInterval] = []
    var waits: [String] = []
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

    func wait(_ missing: TargetLook.Missing, _ left: TimeInterval) -> TargetLook.Waited {
      waits.append("\(missing.rawValue) \(Int((left * 1000).rounded()))")
      if appIsGone { return .no }
      let pool = missing == .preferred ? buttons : buttons + others
      let until = t + left
      let next = pool.filter { $0.to > t && $0.from <= until }.map { max($0.from, t) }.min()
      t = next ?? until
      return next == nil ? .no : .came
    }

    func run(_ boundMs: Int, _ method: TargetLook.Method) -> String? {
      TargetLook.run(
        "x", boundMs: boundMs, method: method,
        clock: .init(now: { self.start.addingTimeInterval(self.t) }, pause: { self.t += $0 }),
        log: { self.lines.append($0) }, look: look, wait: wait)
    }
  }

  private let methods: [TargetLook.Method] = [.again, .wait]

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
    for method in methods {
      let nothing = screen()
      XCTAssertNil(nothing.run(0, method), "\(method)")
      XCTAssertEqual(nothing.lookAt, [0], "\(method)")
      XCTAssertEqual(nothing.waits, [], "\(method)")

      let container = screen(others: [("container", 0, .infinity)])
      XCTAssertEqual(container.run(0, method), "container", "\(method)")
      XCTAssertEqual(container.lookAt, [0], "\(method)")
      XCTAssertEqual(container.waits, [], "\(method)")
    }
  }

  func test_aLookBegunBeforeTheBoundIsFollowedByOneMore() {
    for method in methods {
      // begun at 4.9 s, back at 5.2 s: not the last word
      let s = screen(lookTakes: 0.3)
      var first = true
      let start = s.start
      let found: String? = TargetLook.run(
        "x", boundMs: 5000, method: method,
        clock: .init(now: { start.addingTimeInterval(s.t) }, pause: { s.t += $0 }), log: { _ in },
        look: {
          if first { first = false; s.lookAt.append(0); s.t = 4.8; return .nothing }
          return s.look()
        },
        wait: { _, _ in s.t = 4.9; return .came })
      XCTAssertNil(found, "\(method)")
      XCTAssertEqual(s.lookAt.count, 3, "\(method) \(s.lookAt)")
      XCTAssertEqual(s.lookAt[1], 4.9, "\(method)")
      XCTAssertGreaterThanOrEqual(s.lookAt[2], 5.2, "\(method)")
    }
  }

  func test_whatComesBetweenALookBegunBeforeTheBoundAndItsReturnIsTaken() {
    for method in methods {
      let s = screen(buttons: [("button", 0.2, .infinity)], lookTakes: 0.5)
      XCTAssertEqual(s.run(300, method), "button", "\(method)")
      XCTAssertEqual(s.lookAt.count, 2, "\(method)")
    }
  }

  func test_aMatchThatIsNotAButtonIsTakenAfterTwoSecondsAsTheOnlyOne() {
    for method in methods {
      let s = screen(others: [("container", 0.5, .infinity)])
      XCTAssertEqual(s.run(5000, method), "container", "\(method)")
      // two seconds from when it was first seen, not from when the looking began
      XCTAssertGreaterThanOrEqual(s.lookAt.last!, 2.5, "\(method)")
      XCTAssertLessThan(s.lookAt.last!, 2.75, "\(method)")
    }
  }

  func test_aMatchThatIsNotAButtonIsTakenAtTheLastLookOfAShortBound() {
    for method in methods {
      let s = screen(others: [("container", 0, .infinity)])
      XCTAssertEqual(s.run(700, method), "container", "\(method)")
      XCTAssertGreaterThanOrEqual(s.lookAt.last!, 0.7, "\(method)")
      XCTAssertLessThan(s.lookAt.last!, 0.85, "\(method)")
    }
  }

  func test_aButtonThatComesAfterItsContainerIsTaken() {
    for method in methods {
      let s = screen(buttons: [("button", 1.5, .infinity)], others: [("container", 0, .infinity)])
      XCTAssertEqual(s.run(5000, method), "button", "\(method)")
      XCTAssertGreaterThanOrEqual(s.lookAt.last!, 1.5, "\(method)")
      XCTAssertLessThan(s.lookAt.last!, 1.65, "\(method)")
    }
  }

  func test_aButtonThatComesAtTheThirdLookIsTakenThere() {
    let s = screen(buttons: [("button", 0.2, .infinity)], others: [("container", 0, .infinity)])
    XCTAssertEqual(s.run(5000, .again), "button")
    XCTAssertEqual(s.lookAt.count, 3)
  }

  func test_theTwoSecondsBeginAgainWhenTheOnlyMatchWentAway() {
    for method in methods {
      let s = screen(others: [("first", 0, 1.5), ("second", 2.5, .infinity)])
      XCTAssertEqual(s.run(9000, method), "second", "\(method)")
      XCTAssertGreaterThanOrEqual(s.lookAt.last!, 4.5, "\(method)")
    }
  }

  func test_theWaitIsForWhatIsMissingAndNoLongerThanIsLeft() {
    let s = screen(others: [("container", 1, .infinity)])
    XCTAssertEqual(s.run(5000, .wait), "container")
    XCTAssertEqual(s.waits, ["any 5000", "preferred 2000"])

    let short = screen(others: [("container", 0, .infinity)])
    XCTAssertEqual(short.run(300, .wait), "container")
    XCTAssertEqual(short.waits, ["preferred 300"])
  }

  func test_aLookThatRaisedIsNotTheLastWord() {
    for method in methods {
      for bound in [0, 300] {
        let s = screen(others: [("container", 0, .infinity)])
        // the one look of a bound of zero, or the first begun after the bound
        let whole = screen(others: [("container", 0, .infinity)])
        _ = whole.run(bound, method)
        s.raises = [whole.lookAt.count]
        XCTAssertEqual(s.run(bound, method), "container", "\(method) \(bound)")
        XCTAssertEqual(s.lookAt.count, whole.lookAt.count + 1, "\(method) \(bound)")
        XCTAssertTrue(s.lines.contains { $0.hasSuffix("saw=raised") }, "\(method) \(bound)")
      }
    }
  }

  func test_looksThatGoOnRaisingEndAfterOneMore() {
    for method in methods {
      let s = screen(others: [("container", 0, .infinity)])
      s.raises = Set(1...900)
      XCTAssertNil(s.run(0, method), "\(method)")
      XCTAssertEqual(s.lookAt.count, 2, "\(method)")
    }
  }

  func test_aLookThatRaisedInTheMiddleLeavesTheTwoSecondsRunning() {
    let s = screen(others: [("container", 0, .infinity)])
    s.raises = [10]
    XCTAssertEqual(s.run(9000, .again), "container")
    XCTAssertLessThan(s.lookAt.last!, 2.15)

    let waiting = screen(others: [("container", 0, .infinity)])
    waiting.raises = [2]
    XCTAssertEqual(waiting.run(9000, .wait), "container")
    XCTAssertLessThan(waiting.lookAt.last!, 2.15)
  }

  func test_aWaitThatEndsAtOnceIsFollowedByThePause() {
    let s = screen()
    s.appIsGone = true
    XCTAssertNil(s.run(1000, .wait))
    XCTAssertLessThanOrEqual(s.lookAt.count, 12)
  }

  func test_everyLookAndWaitIsLogged() {
    let s = screen(buttons: [("button", 1.5, .infinity)], lookTakes: 0.05)
    XCTAssertEqual(s.run(5000, .wait), "button")
    XCTAssertEqual(s.lines, [
      "look x method=wait boundMs=5000 n=1 at=978307200000 sinceMs=0 tookMs=50 saw=nothing",
      "wait x for=any at=978307200050 upToMs=4950 tookMs=1450 ended=came",
      "look x method=wait boundMs=5000 n=2 at=978307201500 sinceMs=1500 tookMs=50 saw=preferred",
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

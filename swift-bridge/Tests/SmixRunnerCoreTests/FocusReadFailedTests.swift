import XCTest

@testable import SmixRunnerCore

/// A focused element that could not be read is not told as no focused element.
final class FocusReadFailedTests: XCTestCase {
  private typealias Focused = FocusInTarget.FocusedRead
  private let tapped = FocusInTarget.Tapped(identifier: "email", label: nil)
  private let routes: [(name: String, route: FillSequence.Route, keys: [String])] = [
    ("/fill", .fill, ["look", "deletes(4)", "text"]), ("/clear", .clear, ["look", "deletes(4)"]),
    ("/input-text", .inputText, ["look", "text"]),
  ]

  private func look(_ focused: Focused, roots: @escaping () -> Void = {}) -> FocusInTarget.Look {
    FocusInTarget.lookByQuery(
      tapped: tapped, at: nil,
      .init(focused: { focused }, root: { roots(); return nil }), StandInNode.reader())
  }

  /// The body a route answers when every look's focused query says `focused`.
  private func answered(_ route: FillSequence.Route, _ focused: Focused, keyEvents: Bool) async throws
    -> (log: [String], body: [String: Any])
  {
    let s = FillStandIn("zq-held")
    s.lookScript = { _ in self.look(focused) }
    let ask = FillSequence.Ask(
      text: route == .clear ? "" : "ada", readInterval: 0.5, tapped: tapped, focusBound: 6,
      keyEvents: keyEvents)
    let a: FillSequence.Answer
    switch route {
    case .fill: a = await FillSequence.fill(ask, s.steps)
    case .clear: a = await FillSequence.clear(ask, s.steps)
    case .inputText: a = await FillSequence.type(ask, s.steps)
    }
    let body = try XCTUnwrap(FillSequence.body(a, route: route, stages: nil))
    let object = try JSONSerialization.jsonObject(with: Data(body.utf8))
    return (s.log, try XCTUnwrap(object as? [String: Any]))
  }

  func testTheRefusalSaysWhetherNoElementHeldTheFocusOrItCouldNotBeRead() async throws {
    let says: [(Focused, String)] = [
      (.readFailed, "the keyboard focus could not be looked for (snapshot failed) for 6 s"),
      (.notFound, "no element held the keyboard focus for 6 s"),
    ]
    for (focused, saw) in says {
      for r in routes {
        let (log, body) = try await answered(r.route, focused, keyEvents: false)
        XCTAssertEqual(Set(log), ["look"], r.name)
        XCTAssertGreaterThan(log.count, 1, r.name)
        XCTAssertEqual(body["error"] as? String, "focus_not_seen", r.name)
        XCTAssertEqual(body["saw"] as? String, saw, r.name)
      }
    }
  }

  func testKeyEventsSendTheSameKeysAndSayWhyTheLookWasNotMade() async throws {
    let sent = "the keys were sent without the keyboard focus seen in what was tapped: "
    let says: [(Focused, String)] = [
      (.readFailed, sent + "it could not be looked for (snapshot failed)"),
      (.notFound, sent + "the look said noFocusSeen"),
    ]
    for (focused, saw) in says {
      for r in routes {
        let (log, body) = try await answered(r.route, focused, keyEvents: true)
        XCTAssertEqual(log, r.keys, r.name)
        XCTAssertEqual(body["unreadBecause"] as? String, "focus_not_judged", r.name)
        XCTAssertEqual(body["focusJudged"] as? String, "noFocusSeen", r.name)
        XCTAssertNil(body["focused"], r.name)
        XCTAssertEqual(body["saw"] as? String, saw, r.name)
      }
    }
  }

  func testTheLogSaysOnceThatTheLookWasNotMade() {
    func lines(_ l: FocusInTarget.Look) -> [String] {
      [FocusInTarget.madeLine(ms: 12, snapMs: nil, l), FocusInTarget.notMadeLine(l)].compactMap { $0 }
    }
    var roots = 0
    let failed = look(.readFailed) { roots += 1 }
    XCTAssertEqual(failed, FocusInTarget.notMade(.snapshotFailed))
    XCTAssertEqual(
      lines(failed), ["smix-runner: fill-focus-look not made (snapshot failed): answered noFocusSeen"])
    XCTAssertEqual(
      lines(look(.notFound) { roots += 1 }),
      ["smix-runner: fill-focus-look ms=12 by=query seen=noFocusSeen snapMs=- count=- why=-"])
    XCTAssertEqual(roots, 0)
  }
}

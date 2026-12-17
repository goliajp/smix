import XCTest

@testable import SmixRunnerCore

/// The order of a fill, a clear and a typing, against a stand-in field.
final class FillSequenceTests: XCTestCase {
  private struct ClearCase: Decodable {
    let name: String
    let last: String?
    let placeholder: String?
    let clearsSent: Int
    let sinceFirst: Double
    let expect: String
  }

  private let tapped = FocusInTarget.Tapped(identifier: "email", label: nil)

  // T4
  func testClearDecideAnswersEveryCaseOfTheFixture() throws {
    let data = try Data(contentsOf: TextLandedTests.fixture("clear-cases.json"))
    let cases = try JSONDecoder().decode([ClearCase].self, from: data)
    // only iOS reads a field with no String: those cases are not in the shared file
    let more: [(last: String?, same: Bool, twice: Bool, at: Double, want: FillSequence.ClearStep)] = [
      (nil, true, true, 0.1, .empty),
      (nil, true, true, 2.4, .empty),
      (nil, true, false, 2.4, .residue),
      ("", false, false, 0.1, .lookAgain),
      ("zq", false, false, 0.6, .lookAgain),
      ("zq", false, false, 2.0, .residue),
    ]
    XCTAssertEqual([cases.count, more.count], [7, 6])
    for c in cases {
      let got = FillSequence.clearDecide(
        last: c.last, placeholder: c.placeholder, sameField: true, noStringTwice: false,
        clearsSent: c.clearsSent, sinceFirst: c.sinceFirst, bound: 2)
      let word: String
      switch got {
      case .empty: word = "empty"
      case .clearAgain(let n): word = "clearAgain(\(n))"
      case .lookAgain: word = "lookAgain"
      case .residue: word = "residue"
      }
      XCTAssertEqual(word, c.expect, c.name)
    }
    // without a placeholder, one read that gave no String is not an empty field
    for (i, c) in more.enumerated() {
      let got = FillSequence.clearDecide(
        last: c.last, placeholder: nil, sameField: c.same, noStringTwice: c.twice, clearsSent: 1,
        sinceFirst: c.at, bound: 2)
      XCTAssertEqual(got, c.want, "case \(i)")
    }
  }

  func testTheClearsBoundCountsFromTheEndOfTheFirstClear() async {
    let slow = FillStandIn("zq")
    slow.deleteSeconds = 2.5
    let a = await FillSequence.fill(.init(text: "ada"), slow.steps)
    XCTAssertEqual(a.kind, .matched)
    XCTAssertEqual(slow.textSends, 1)
    let late = FillStandIn("zq", deletesTakeFrom: 2)
    late.deleteSeconds = 2.5
    let b = await FillSequence.fill(.init(text: "ada"), late.steps)
    XCTAssertEqual(Array(late.log.prefix(3)), ["read", "deletes(6)", "read"])
    XCTAssertEqual(b.kind, .matched, "the first read after a slow clear was taken as the bound")
    XCTAssertEqual(late.textSends, 1)
  }

  // T5 (a), (b)
  func testNothingIsTypedIntoAFieldThatStaysFull() async {
    let stuck = FillStandIn("zq-held", deletesTakeFrom: 99)
    let a = await FillSequence.fill(.init(text: "ada"), stuck.steps)
    XCTAssertEqual(Array(stuck.log.prefix(2)), ["read", "deletes(11)"])
    XCTAssertEqual([stuck.textSends, stuck.deleteRuns], [0, 2])
    XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "zq-held"))
    XCTAssertEqual(a.clears, 2)
    let second = FillStandIn("zq-held", deletesTakeFrom: 2)
    let b = await FillSequence.fill(.init(text: "ada"), second.steps)
    XCTAssertEqual([second.textSends, second.deleteRuns], [1, 2])
    XCTAssertEqual(b.kind, .matched)
    XCTAssertEqual(b.beforeText?.count, 7)
  }

  // T5 (c), (d), (e), (f)
  func testTheRequestKeysAndTheBodiesTexts() async throws {
    let req = try KeyboardRoute.decodeFill(
      Data(#"{"selector":{"text":"_focused_"},"text":"ada","focusFrame":[0,0,1,1]}"#.utf8))
    let c = FillStandIn("")
    _ = await FillSequence.fill(req.ask, c.steps)
    XCTAssertEqual(c.textSends, 1)

    for secret in [true, false] {
      let field = FillStandIn("")
      field.rewrite = { $0.uppercased() }
      let a = await FillSequence.fill(.init(text: "ada", secret: secret), field.steps)
      XCTAssertEqual(a.kind, .differs)
      let body = FillSequence.body(a, route: .fill, stages: nil) ?? ""
      XCTAssertEqual(body.components(separatedBy: "\"heldText\"").count - 1, secret ? 0 : 1, body)
    }

    let typedOn = FillStandIn("abc")
    let e = await FillSequence.fill(.init(text: "def", clearFirst: false), typedOn.steps)
    XCTAssertEqual(e.kind, .matched)
    XCTAssertEqual(e.beforeText?.count, 3)
    let typed = FillStandIn("abc")
    let e2 = await FillSequence.type(.init(text: "def"), typed.steps)
    XCTAssertEqual(e2.kind, .matched)
    XCTAssertEqual(e2.beforeText?.count, 3)

    let gone = FillStandIn("")
    gone.readOverride = { i in
      i == 0 ? .absent
        : .of(.init(typeNumber: 49, identifier: "email", label: "", frame: [0, 100, 300, 40],
                    value: nil, placeholder: nil))
    }
    let f = await FillSequence.fill(.init(text: "ada"), gone.steps)
    XCTAssertEqual(gone.log.filter { $0.hasPrefix("deletes") }, ["deletes(4)"])
    XCTAssertEqual(gone.textSends, 1)
    XCTAssertEqual(f.kind, .unread("no_value"))
  }

  // T5 (g), (h), (j), (k)
  func testTheFocusIsJudgedInTheReadBeforeTheKeys() async {
    let g = FillStandIn("zq-held")
    let ga = await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), g.steps)
    XCTAssertEqual(g.log.first, "look")
    XCTAssertEqual([g.looks, g.readsBeforeFirstDelete, g.sleepsBeforeFirstDelete], [1, 0, 0])
    XCTAssertEqual(ga.kind, .matched)
    XCTAssertEqual(ga.focusJudged, "in")

    for verb in ["fill", "type"] {
      let h = FillStandIn("zq-held")
      h.lookScript = { _ in FillStandIn.elsewhere }
      let ask = FillSequence.Ask(text: "ada", tapped: tapped, focusBound: 6)
      let a = verb == "fill"
        ? await FillSequence.fill(ask, h.steps) : await FillSequence.type(ask, h.steps)
      XCTAssertEqual([h.textSends, h.deleteRuns], [0, 0], verb)
      guard case .focusNotInTarget(let focused, true) = a.kind else {
        return XCTFail("\(verb): \(a.kind)")
      }
      XCTAssertEqual(focused.identifier, "other")
      XCTAssertGreaterThanOrEqual(a.waitedMs, 6000)
      XCTAssertGreaterThan(h.looks, 1)
    }
    let third = FillStandIn("zq-held")
    third.lookScript = { $0 < 2 ? FillStandIn.elsewhere : nil }
    _ = await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), third.steps)
    XCTAssertEqual([third.textSends, third.looks, third.sleepsBeforeFirstDelete], [1, 3, 2])

    let j = FillStandIn("")
    let ja = await FillSequence.fill(.init(text: "ada"), j.steps)
    XCTAssertEqual(j.looks, 0)
    XCTAssertNil(ja.focusJudged)
  }

  // T5 (i)
  func testALookThatSawNoFocusIsFollowedByOneReadOnlyInTheSnapshotForm() async {
    func run(_ readByQuery: Bool, field: String?) async -> (FillStandIn, FillSequence.Answer) {
      let s = FillStandIn(field ?? "")
      s.lookScript = { _ in .init(seen: .noFocusSeen, read: .absent, readByQuery: readByQuery) }
      if field == nil {
        s.readOverride = { i in
          i == 0 && !readByQuery ? .absent
            : .of(.init(typeNumber: 49, identifier: "email", label: "", frame: [0, 100, 300, 40],
                        value: nil, placeholder: nil))
        }
      }
      return (s, await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), s.steps))
    }
    let (found, a) = await run(false, field: "zq-held")
    XCTAssertEqual([found.looks, found.readsBeforeFirstDelete, found.sleepsBeforeFirstDelete], [1, 1, 0])
    XCTAssertEqual(found.log.first { $0.hasPrefix("deletes") }, "deletes(11)")
    XCTAssertEqual(found.textSends, 1)
    XCTAssertEqual(a.kind, .matched)
    XCTAssertEqual(a.focusJudged, "noFocusSeen")
    XCTAssertEqual(a.beforeText?.count, 7)
    for readByQuery in [false, true] {
      let (none, b) = await run(readByQuery, field: nil)
      XCTAssertEqual(none.readsBeforeFirstDelete, readByQuery ? 0 : 1)
      XCTAssertEqual(none.log.first { $0.hasPrefix("deletes") }, "deletes(4)")
      XCTAssertEqual(b.kind, .unread("no_value"))
      XCTAssertEqual(b.focusJudged, "noFocusSeen")
    }
    let notSeen = FillStandIn("zq-held")
    notSeen.lookScript = { _ in .init(seen: .tappedNotSeen, read: notSeen.fieldRead, readByQuery: true) }
    let c = await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), notSeen.steps)
    XCTAssertEqual([notSeen.looks, notSeen.readsBeforeFirstDelete, notSeen.sleepsBeforeFirstDelete], [1, 0, 0])
    XCTAssertEqual(c.focusJudged, "tappedNotSeen")
  }

  // T5 (l)
  func testAClearFollowsTheFillsRule() async {
    let away = FillStandIn("zq-held")
    away.lookScript = { _ in FillStandIn.elsewhere }
    let a = await FillSequence.clear(.init(text: "", tapped: tapped, focusBound: 6), away.steps)
    XCTAssertEqual(away.deleteRuns, 0)
    guard case .focusNotInTarget = a.kind else { return XCTFail("\(a.kind)") }
    XCTAssertGreaterThanOrEqual(a.waitedMs, 6000)
    XCTAssertGreaterThan(away.looks, 1)
    let third = FillStandIn("zq-held")
    third.lookScript = { $0 < 2 ? FillStandIn.elsewhere : nil }
    let b = await FillSequence.clear(.init(text: "", tapped: tapped, focusBound: 6), third.steps)
    XCTAssertEqual(Array(third.log.prefix(4)), ["look", "look", "look", "deletes(11)"])
    XCTAssertEqual(b.kind, .cleared)
    XCTAssertEqual(b.focusJudged, "in")
    XCTAssertEqual(b.beforeText?.count, 7)
    let plain = FillStandIn("zq-held")
    let c = await FillSequence.clear(.init(text: ""), plain.steps)
    XCTAssertEqual(plain.looks, 0)
    XCTAssertEqual(plain.log.first, "read")
    XCTAssertNil(c.focusJudged)
  }

  // T5: a clear whose first read found no focused element says the field left
  func testAClearThatFoundNoFieldSaysItLeft() async {
    let gone = FillStandIn("zq-held")
    gone.readOverride = { _ in .absent }
    let a = await FillSequence.clear(.init(text: ""), gone.steps)
    XCTAssertEqual(gone.log, ["read", "deletes(4)"])
    XCTAssertEqual(a.kind, .unread("field_left"))
    let noValue = FillStandIn("zq-held")
    noValue.readOverride = { _ in
      .of(.init(typeNumber: 49, identifier: "email", label: "", frame: [0, 100, 300, 40],
                value: nil, placeholder: nil))
    }
    let b = await FillSequence.clear(.init(text: ""), noValue.steps)
    XCTAssertEqual(noValue.log, ["read", "deletes(4)"])
    XCTAssertEqual(b.kind, .unread("no_value"))
  }

  func testAnAnswerWhoseFocusMovedSaysNothingOfTheOtherField() async {
    // the field typed into, and the one that holds the focus after the keys
    for (masked, other, type) in [(false, "pin", 50), (true, "email", 49)] as [(Bool, String, UInt)] {
      let s = FillStandIn("")
      s.identifier = masked ? "pin" : "email"
      s.masked = masked
      s.readOverride = { $0 == 0 ? nil : s.read("xyz", identifier: other, type: type) }
      let a = await FillSequence.fill(.init(text: "abc"), s.steps)
      XCTAssertEqual(s.textSends, 1, other)
      XCTAssertEqual(a.kind, .unread("focus_moved"), other)
      XCTAssertEqual(a.masked, masked, other)
      XCTAssertEqual(a.identifiedBy, .identifier, other)
      XCTAssertNil(a.heldLength, other)
      let body = FillSequence.body(a, route: .fill, stages: nil) ?? ""
      XCTAssertTrue(body.contains(#""masked":\#(masked)"#), body)
      XCTAssertTrue(body.contains(#""beforeLength":0"#), body)
      XCTAssertFalse(body.contains("heldLength"), body)
    }
    // no field was read before the keys: the first one read after them is the field
    let late = FillStandIn("")
    let reads = [
      .absent, late.read("•••", identifier: "pin", type: 50), late.read("xyz", identifier: "email"),
    ]
    late.readOverride = { reads[$0] }
    let l = await FillSequence.fill(.init(text: "abc"), late.steps)
    XCTAssertEqual(late.reads, 3)
    XCTAssertEqual(l.kind, .unread("focus_moved"))
    XCTAssertTrue(l.masked)
    XCTAssertEqual(l.identifiedBy, .identifier)
    XCTAssertNil(l.heldLength)
    let stays = FillStandIn("")
    stays.masked = true
    let a = await FillSequence.fill(.init(text: "abc"), stays.steps)
    XCTAssertEqual(a.kind, .matched)
    XCTAssertTrue(a.masked)
    XCTAssertEqual(a.heldLength, 3)
  }
}

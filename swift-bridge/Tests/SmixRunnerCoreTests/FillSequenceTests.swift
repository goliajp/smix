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
      case .tapAgain(_, let n): word = "tapAgain(\(n))"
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
      guard case .focusNotInTarget(let focused, true, true) = a.kind else {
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

  // T2: per operation, a look that does not see the focus in the target
  private enum Op: CaseIterable { case fill, type, clear }

  private func run(_ op: Op, _ ask: FillSequence.Ask, _ s: FillStandIn) async -> FillSequence.Answer {
    switch op {
    case .fill: return await FillSequence.fill(ask, s.steps)
    case .type: return await FillSequence.type(ask, s.steps)
    case .clear: return await FillSequence.clear(ask, s.steps)
    }
  }

  private func ask(_ op: Op, keyEvents: Bool = false) -> FillSequence.Ask {
    .init(text: op == .clear ? "" : "ada", tapped: pointed, focusBound: 6, keyEvents: keyEvents)
  }

  private let pointed = FocusInTarget.Tapped(identifier: "email", label: nil, point: [0.5, 0.1])

  /// The looks that do not go on, each with what it is refused as at the bound.
  private func looksThatWait(_ other: String) -> [(String, FocusInTarget.Look, FillSequence.Answer.Kind)] {
    let o = FillStandIn.otherRead(other)
    return [
      ("noFocusSeen", .init(seen: .noFocusSeen, read: .absent, readByQuery: true), .focusNotSeen(notMade: nil)),
      ("tappedNotSeen off the point", .init(seen: .tappedNotSeen, read: o, readByQuery: false),
       .focusNotInTarget(focused: o, tappedTakesText: false, tappedSeen: false)),
      ("elsewhere", .init(seen: .elsewhere(tappedTakesText: true), read: o, readByQuery: false),
       .focusNotInTarget(focused: o, tappedTakesText: true, tappedSeen: true)),
      ("not made", .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .rootSnapshotFailed),
       .focusNotSeen(notMade: .rootSnapshotFailed)),
    ]
  }

  func testALookThatDoesNotSeeTheFocusInTheTargetSendsNothing() async {
    for op in Op.allCases {
      var rows = 0
      for other in ["keep-me-zq", "abc"] {
        for (name, look, kind) in looksThatWait(other) {
          let s = FillStandIn("zq-held")
          s.other = other
          s.lookScript = { _ in look }
          let a = await run(op, ask(op), s)
          let row = "\(op) \(name) \(other)"
          XCTAssertEqual(Set(s.log), ["look"], row)
          XCTAssertGreaterThan(s.looks, 1, row)
          XCTAssertEqual([s.other, s.value], [other, "zq-held"], row)
          XCTAssertEqual(a.kind, kind, row)
          XCTAssertGreaterThanOrEqual(a.waitedMs, 6000, row)
          rows += 1
        }
      }
      XCTAssertEqual(rows, 8, "\(op)")
    }
  }

  func testKeyEventsSendTheirKeysAfterOneLookAndReadNothing() async {
    let keys: [Op: [String]] = [
      .fill: ["look", "deletes(4)", "text"], .type: ["look", "text"], .clear: ["look", "deletes(4)"],
    ]
    let after: [Op: [String: String]] = [
      .fill: ["keep-me-zq": "keep-mada", "abc": "ada"], .type: ["keep-me-zq": "keep-me-zqada", "abc": "abcada"],
      .clear: ["keep-me-zq": "keep-m", "abc": ""],
    ]
    for op in Op.allCases {
      var rows = 0
      for other in ["keep-me-zq", "abc"] {
        for (name, look, _) in looksThatWait(other) {
          let s = FillStandIn("zq-held")
          s.other = other
          s.lookScript = { _ in look }
          // two real reads are there to be taken after the keys
          s.readOverride = { $0 < 2 ? s.read("zq-heldada") : nil }
          let a = await run(op, ask(op, keyEvents: true), s)
          let row = "\(op) \(name) \(other)"
          XCTAssertEqual(s.log, keys[op], row)
          XCTAssertEqual(s.reads, 0, row)
          XCTAssertEqual(s.other, after[op]?[other], row)
          XCTAssertEqual(a.kind, .unread("focus_not_judged"), row)
          XCTAssertEqual(a.focusJudged, look.seen.word, row)
          XCTAssertEqual(a.focused, look.seen == .noFocusSeen ? nil : look.read, row)
          XCTAssertNil(a.beforeText, row)
          XCTAssertNil(a.heldLength, row)
          XCTAssertEqual(a.clears, op == .type ? nil : 1, row)
          rows += 1
        }
      }
      XCTAssertEqual(rows, 8, "\(op)")
    }
  }

  /// Which field took the text: by its identifier, type and frame, never its text.
  func testAnAnswerAfterTheKeysNamesTheFieldTheyWentTo() async {
    let named = #""focused":{"identifier":"email","type":"textField","frame":["#
    for (op, route) in [(Op.fill, FillSequence.Route.fill), (.type, .inputText)] {
      let s = FillStandIn("zq-held")
      let a = await run(op, ask(op), s)
      XCTAssertEqual(a.kind, .matched, "\(op)")
      let body = FillSequence.body(a, route: route, stages: nil) ?? ""
      XCTAssertEqual(body.components(separatedBy: named).count - 1, 1, body)
      XCTAssertFalse(body.contains("zq-held"), body)
      // the caller named no target, so nothing was judged
      let plain = await FillSequence.fill(.init(text: "ada"), FillStandIn("").steps)
      let unasked = FillSequence.body(plain, route: route, stages: nil) ?? ""
      XCTAssertFalse(unasked.contains("focused"), unasked)
    }
  }

  func testKeyEventsWithTheFocusInTheTargetAreAnOrdinaryFill() async {
    var rows = 0
    for op in Op.allCases {
      for inBox in [false, true] {
        let s = FillStandIn("zq-held")
        if inBox { s.lookScript = { _ in .init(seen: .inBox, read: s.fieldRead, readByQuery: true) } }
        let a = await run(op, ask(op, keyEvents: true), s)
        let row = "\(op) inBox \(inBox)"
        XCTAssertEqual(a.kind, op == .clear ? .cleared : .matched, row)
        XCTAssertEqual(a.focusJudged, inBox ? "inBox" : "in", row)
        XCTAssertEqual(a.beforeText, "zq-held", row)
        XCTAssertEqual(s.log.first { $0.hasPrefix("deletes") }, op == .type ? nil : "deletes(11)", row)
        XCTAssertGreaterThan(s.reads, 0, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 6)
    let failing = FillStandIn("zq-held")
    failing.lookScript = { _ in FillStandIn.elsewhere }
    failing.deletesFail = true
    let f = await run(.fill, ask(.fill, keyEvents: true), failing)
    XCTAssertEqual(f.kind, .sendFailed)
    XCTAssertEqual(failing.textSends, 0)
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

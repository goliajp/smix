import XCTest

@testable import SmixRunnerCore

/// What the clear's poll takes as an emptied field, and as the same field.
final class FillEmptyFormTests: XCTestCase {
  private let forms: [(name: String, form: FillStandIn.EmptyForm)] = [
    ("empty string", .emptyString), ("missing", .missing), ("not a string", .notString),
    ("placeholder", .placeholder("type here")),
  ]
  private let verbs = ["fill", "clear"]

  private func run(_ verb: String, _ s: FillStandIn, text: String = "ada") async -> FillSequence.Answer {
    verb == "fill"
      ? await FillSequence.fill(.init(text: text), s.steps)
      : await FillSequence.clear(.init(text: ""), s.steps)
  }

  private func body(_ a: FillSequence.Answer, _ route: FillSequence.Route = .clear) -> String {
    FillSequence.body(a, route: route, stages: (4, 5)) ?? ""
  }

  private func assertNotReadEmpty(
    _ a: FillSequence.Answer, _ verb: String, _ name: String = "", line: UInt = #line
  ) {
    XCTAssertEqual(a.kind, verb == "fill" ? .notReadEmpty : .unread("read_failed"), "\(verb) \(name)", line: line)
  }

  // E1
  func testAFieldThatHeldTextIsTypedIntoOnceItReadsEmpty() async {
    let one = ["read", "deletes(11)", "read", "text", "read", "read"]
    let two = ["read", "deletes(11)", "read", "read", "text", "read", "read"]
    XCTAssertEqual(forms.count, 4)
    for (name, form) in forms {
      let s = FillStandIn("zq-held")
      s.emptyForm = form
      let a = await run("fill", s)
      XCTAssertEqual(a.kind, .matched, name)
      XCTAssertEqual(s.textSends, 1, name)
      XCTAssertEqual(a.beforeText?.count, 7, name)
      let pair = form == .missing || form == .notString
      XCTAssertEqual(s.log, pair ? two : one, name)
      if pair {
        let kind: FillSequence.ClearRead.Value = form == .missing ? .missing : .notAString
        XCTAssertEqual(a.clearReads.map(\.valueKind), [kind, kind], name)
        XCTAssertEqual(a.clearReads.map(\.decision), [.lookAgain, .empty], name)
      }
    }
  }

  // E2
  func testAClearSaysAFieldThatHeldTextWasReadEmpty() async {
    XCTAssertEqual(forms.count, 4)
    for (name, form) in forms {
      let s = FillStandIn("abc")
      s.emptyForm = form
      let a = await run("clear", s)
      XCTAssertEqual(a.kind, .cleared, name)
      XCTAssertEqual([a.clears, a.heldLength], [1, 0], name)
      for key in [#""readOutcome":"matched""#, #""clears":1"#, #""stages":{"daemon_send_ms":5,"focus_ms":4}"#] {
        XCTAssertTrue(body(a).contains(key), "\(name): \(key) not in \(body(a))")
      }
    }
  }

  // E3
  func testAFirstReadWithoutAStringIsNotAnEmptyField() async {
    let filled = FillStandIn("")
    filled.emptyForm = .missing
    let a = await run("fill", filled)
    XCTAssertEqual(Array(filled.log.prefix(4)), ["read", "deletes(4)", "text", "read"])
    XCTAssertNil(a.beforeText)
    XCTAssertEqual(a.clearReads, [])
    let cleared = FillStandIn("")
    cleared.emptyForm = .missing
    let b = await run("clear", cleared)
    XCTAssertEqual(b.kind, .unread("no_value"))
    XCTAssertEqual(b.clears, 1)
  }

  // E4
  func testAnElementThatTakesNoTextIsNotAnEmptyField() async {
    let s = FillStandIn("zq-held")
    // no value and no placeholder: two nils are not a field that reads its placeholder
    s.readOverride = { $0 == 0 ? nil : s.read(nil, type: 1, placeholder: nil) }
    assertNotReadEmpty(await run("fill", s), "fill")
    XCTAssertEqual([s.textSends, s.deleteRuns], [0, 1])
    XCTAssertGreaterThan(s.reads, 10)
  }

  // E5 (a) to (d)
  func testAnotherFieldIsNeitherEmptyNorClearedNorWhatRemains() async {
    let others: [(name: String, read: (FillStandIn) -> TextLanded.Read)] = [
      ("a: empty string", { $0.read("", identifier: "other", type: 49) }),
      ("b: its placeholder", { $0.read("type here", identifier: "other", type: 49, placeholder: "type here") }),
      ("c: no string", { $0.read(nil, identifier: "other", type: 49) }),
      ("d: text", { $0.read("abc", identifier: "other", type: 49) }),
    ]
    var runs = 0
    for (name, other) in others {
      for verb in verbs {
        for masked in [false, true] {
          let s = FillStandIn("zq-held")
          s.masked = masked
          s.readOverride = { $0 == 0 ? nil : other(s) }
          let a = await run(verb, s)
          assertNotReadEmpty(a, verb, name)
          XCTAssertEqual([s.textSends, s.deleteRuns], [0, 1], "\(verb) \(name)")
          let body = body(a, verb == "fill" ? .fill : .clear)
          XCTAssertTrue(body.contains(#""masked":\#(masked)"#), "\(verb) \(name): \(body)")
          XCTAssertFalse(body.contains("abc"), body)
          XCTAssertFalse(body.contains("remainsLength"), body)
          runs += 1
        }
      }
    }
    XCTAssertEqual(runs, 16)
  }

  // E5 (e)
  func testTheFieldsOwnReadIsJudgedOnceTheFocusIsBack() async {
    let s = FillStandIn("zq-held")
    s.readOverride = { [1, 2].contains($0) ? s.read("", identifier: "other") : nil }
    let a = await run("fill", s)
    XCTAssertEqual(a.kind, .matched)
    XCTAssertEqual(s.log, ["read", "deletes(11)", "read", "read", "read", "text", "read", "read"])
    XCTAssertEqual(a.clearReads.map(\.same), [false, false, true])
  }

  // E6
  func testOnlyTwoReadsInARowCount() async {
    let gaps = FillStandIn("zq-held")
    gaps.emptyForm = .missing
    gaps.readOverride = { $0 > 0 && $0 % 2 == 0 ? .absent : nil }
    let a = await run("fill", gaps)
    XCTAssertEqual(a.kind, .notReadEmpty)
    XCTAssertEqual(gaps.textSends, 0)
    XCTAssertGreaterThan(gaps.reads, 10)
    let away = FillStandIn("zq-held")
    away.emptyForm = .missing
    away.readOverride = { $0 == 2 ? away.read(nil, identifier: "other") : nil }
    let b = await run("fill", away)
    XCTAssertEqual(b.kind, .matched)
    XCTAssertEqual(b.clearReads.count, 4)
    XCTAssertEqual(b.clearReads.map(\.decision), [.lookAgain, .lookAgain, .lookAgain, .empty])
  }

  // a clear that ends without a field still says what the field held before it
  func testAClearWhoseFieldLeftSaysWhatItHeld() async {
    let s = FillStandIn("zq-held")
    s.readOverride = { $0 == 0 ? nil : .absent }
    let a = await run("clear", s)
    XCTAssertEqual(a.kind, .unread("field_left"))
    XCTAssertEqual(s.deleteRuns, 1)
    for key in [#""unreadBecause":"field_left""#, #""masked":false"#, #""beforeLength":7"#] {
      XCTAssertTrue(body(a).contains(key), "\(key) not in \(body(a))")
    }
  }

  // E7
  func testAnIdentifierGainedLostOrChangedIsAnotherField() async {
    let pairs = [("email", ""), ("", "email"), ("full", "empty")]
    XCTAssertEqual(pairs.count, 3)
    for (first, later) in pairs {
      for verb in verbs {
        let s = FillStandIn("zq-held")
        s.identifier = first
        s.readOverride = { $0 == 0 ? nil : s.read("", identifier: later) }
        assertNotReadEmpty(await run(verb, s), verb, "\(first) to \(later)")
        XCTAssertEqual([s.textSends, s.deleteRuns], [0, 1], "\(first) to \(later)")
      }
    }
  }

  // E8
  func testAFieldWithoutAnIdentifierThatMovesIsNotRefused() async {
    func moving(_ identifier: String) -> FillStandIn {
      let s = FillStandIn("zq-held")
      s.identifier = identifier
      s.emptyForm = .missing
      s.readOverride = { i in
        s.frame = i == 0 ? [0, 600, 300, 40] : [0, 300, 300, 40]
        return nil
      }
      return s
    }
    for (identifier, after) in [("", FillSequence.Answer.Kind.unread("focus_moved")), ("email", .matched)] {
      let c = moving(identifier)
      let cleared = await run("clear", c)
      XCTAssertEqual(cleared.kind, .cleared, identifier)
      XCTAssertEqual(cleared.clears, 1, identifier)
      let f = moving(identifier)
      let filled = await run("fill", f)
      XCTAssertEqual([f.deleteRuns, f.textSends], [1, 1], identifier)
      XCTAssertEqual(filled.kind, after, identifier)
      XCTAssertEqual(filled.identifiedBy, identifier.isEmpty ? .typeAndFrame : .identifier, identifier)
      for s in [c, f] {
        XCTAssertEqual([s.readsBeforeFirstDelete, s.sleepsBeforeFirstDelete], [1, 0], identifier)
      }
    }
    for value in ["", nil] as [String?] {
      let s = FillStandIn("zq-held")
      s.identifier = ""
      s.readOverride = { $0 == 0 ? nil : s.read(value, type: 50) }
      assertNotReadEmpty(await run("fill", s), "fill", "type 50")
      XCTAssertEqual(s.textSends, 0)
    }
  }

  /// A field whose first two poll reads give no String whatever it holds.
  private func silent(_ held: String, keeps: String) -> FillStandIn {
    let s = FillStandIn(held)
    s.deleteTakes = { _, _ in keeps }
    s.readOverride = { [1, 2].contains($0) ? s.read(nil) : nil }
    return s
  }

  // E9
  func testTextTheFieldKeptAndWasTypedOntoDiffers() async {
    let s = silent("zq-held", keeps: "zq-held")
    let a = await run("fill", s, text: "new")
    XCTAssertEqual(a.kind, .differs)
    XCTAssertEqual(a.heldText, "zq-heldnew")
    XCTAssertEqual(s.textSends, 1)
  }

  // E10: what trusting two such reads lets through
  func testAFieldThatWithholdsTextItKeptIsTakenAsEmpty() async {
    var recorded = 0
    for (held, keeps, want, masked) in [
      ("new", "new", "new", false), ("xnew", "new", "new", false), ("abc", "abc", "xyz", true),
    ] {
      let s = silent(held, keeps: keeps)
      s.masked = masked
      s.rewrite = { _ in keeps }
      let a = await run("fill", s, text: want)
      XCTAssertEqual(a.kind, .matched, held)
      XCTAssertEqual([s.deleteRuns, s.textSends], [1, 1], held)
      XCTAssertEqual(a.heldLength, 3, held)
      XCTAssertEqual(s.value, keeps)
      recorded += 1
    }
    let s = silent("abc", keeps: "abc")
    let a = await run("clear", s)
    XCTAssertEqual(a.kind, .cleared)
    XCTAssertEqual(a.heldLength, 0)
    XCTAssertEqual(s.value, "abc")
    recorded += 1
    XCTAssertEqual(recorded, 4)
  }
}

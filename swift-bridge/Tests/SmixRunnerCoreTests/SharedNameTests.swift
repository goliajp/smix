import XCTest

@testable import SmixRunnerCore

/// A name that more than one element has decides nothing; the place of the tap does.
final class SharedNameTests: XCTestCase {
  private typealias N = StandInNode
  private typealias Look = FocusInTarget.Look
  private typealias Shared = FocusInTarget.Shared

  private let top: [Double] = [0, 100, 300, 40]
  private let low: [Double] = [0, 400, 300, 40]
  private let inTop: [Double] = [150, 120]
  private let inLow: [Double] = [150, 420]
  private let off: [Double] = [150, 700]
  private let away = FocusInTarget.Seen.elsewhere(tappedTakesText: true)
  private let twoWithPlace = Shared(count: 2, areFields: true, hasPlace: true)
  private let twoNoPlace = Shared(count: 2, areFields: true, hasPlace: false)

  private func tapped(_ id: String?, _ label: String?, _ at: [Double]?) -> FocusInTarget.Tapped {
    .init(identifier: id, label: label, point: at.map { [$0[0] / 390, $0[1] / 844] })
  }

  private func look(_ root: N, id: String? = nil, label: String? = nil, at: [Double]?) -> Look {
    FocusInTarget.look(in: root, tapped: tapped(id, label, at), at: at, N.reader())
  }

  private func byQuery(_ field: N, _ root: N?, id: String? = nil, label: String? = nil, at: [Double]?)
    -> (look: Look, roots: Int)
  {
    var roots = 0
    let l = FocusInTarget.lookByQuery(
      tapped: tapped(id, label, at), at: at,
      .init(focused: { .read(field.raw) }, root: { roots += 1; return root }), N.reader())
    return (l, roots)
  }

  private func first(_ id: String = "twin", label: String = "") -> N {
    N(id: id, label: label, type: 49, frame: top, value: "a-zq")
  }

  /// The field that holds the focus, below `first`.
  private func second(_ id: String = "twin", label: String = "") -> N {
    N(id: id, label: label, type: 49, frame: low, value: "b-zq", focused: true)
  }

  /// Four ways two fields come under one name, the focus in the second.
  private var twins: [(row: String, root: N, focused: N, id: String?, label: String?)] {
    [
      ("one identifier", N([first(), second()]), second(), "twin", nil),
      ("the identifier on a common ancestor", N([N(id: "box", [first("p"), second("q")])]), second("q"), "box", nil),
      ("one label, no identifiers", N([first("", label: "Qty"), second("", label: "Qty")]),
       second("", label: "Qty"), nil, "Qty"),
      ("a named editable parent", N([N(id: "box", type: 52, [first("p"), second("q")])]), second("q"), "box", nil),
    ]
  }

  func testTwoFieldsOfOneNameAreToldApartByThePlace() {
    for t in twins {
      let read = TextLanded.Read.of(t.focused.raw)
      let places: [(String, [Double]?, FocusInTarget.Seen, Shared?)] = [
        ("the tap in the other", inTop, away, twoWithPlace), ("no place", nil, away, twoNoPlace),
        ("the tap in the focused one", inLow, .inBox, nil),
      ]
      for (name, at, seen, shared) in places {
        let want = Look(seen: seen, read: read, readByQuery: false, counted: .full, shared: shared)
        XCTAssertEqual(look(t.root, id: t.id, label: t.label, at: at), want, "\(t.row), \(name)")
        let q = byQuery(t.focused, t.root, id: t.id, label: t.label, at: at)
        XCTAssertEqual(q.look, want, "\(t.row), \(name), by query")
        XCTAssertEqual(q.roots, 1, t.row)
      }
    }
    XCTAssertEqual(twins.count, 4)
  }

  func testANameOfOneFieldStillDecides() {
    let input = N(type: 49, frame: [10, 110, 200, 30], value: "b-zq", focused: true)
    let rows: [(String, N, [Double]?)] = [
      ("its frame moved off the point", N([second()]), off),
      ("a wrapper and its field", N([N(id: "twin", frame: top, [input])]), off),
      ("a search field and its input", N([N(id: "twin", type: 45, frame: top, [input])]), off),
      ("a wrapper inside a wrapper", N([N(id: "twin", [N(id: "twin", [input])])]), off),
      ("no place", N([second()]), nil),
      ("a text of the same name beside it", N([N(id: "twin", type: 48, frame: top), second()]), inTop),
    ]
    for (name, root, at) in rows {
      let l = look(root, id: "twin", at: at)
      XCTAssertEqual(l.seen, .inTarget, name)
      XCTAssertEqual(l.counted, .full, name)
      XCTAssertNil(l.shared, name)
    }
    XCTAssertEqual(rows.count, 6)
  }

  // the focus is in an element without the name, its centre in one that has it
  func testACentreInsideOneOfTwoCarriersDecidesNothing() {
    let input = N(type: 49, frame: [10, 110, 200, 20], focused: true)
    let frame = N(label: "Qty", frame: top)
    let caption = N(label: "Qty", type: 48, frame: [0, 80, 60, 15])
    let read = TextLanded.Read.of(input.raw)
    let two = N([caption, frame, input])
    XCTAssertEqual(
      look(two, label: "Qty", at: off),
      Look(seen: .elsewhere(tappedTakesText: false), read: read, readByQuery: false, counted: .full,
           shared: .init(count: 2, areFields: false, hasPlace: true)))
    XCTAssertEqual(look(two, label: "Qty", at: inTop).seen, .inBox)
    XCTAssertEqual(
      look(two, label: "Qty", at: nil).shared, .init(count: 2, areFields: false, hasPlace: false))
    XCTAssertEqual(look(N([frame, input]), label: "Qty", at: off).seen, .inTarget)
    // one of the two takes text
    let l = look(N([first("", label: "Qty"), caption, input]), label: "Qty", at: off)
    XCTAssertEqual(l.seen, away)
    XCTAssertEqual(l.shared, .init(count: 2, areFields: false, hasPlace: true))
  }

  // by query, where the focused element carries the name: what one snapshot changes
  func testTheSnapshotOnlyTakesTheQuerysYesAway() {
    let stop = N(id: "x", casts: false)
    let focused = N(id: "twin", type: 49, frame: low, value: "from query", focused: true)
    let query = TextLanded.Read.of(focused.raw)
    let unfocused = N(id: "twin", type: 49, frame: [0, 200, 300, 40])
    let other = N(id: "other", type: 49, frame: [0, 600, 300, 40], value: "zq", focused: true)
    let snapshot = TextLanded.Read.of(second().raw)
    func held(_ why: FocusInTarget.Counted.Why) -> Look {
      Look(seen: .inTarget, read: query, readByQuery: true, counted: .partial(why))
    }
    let rows: [(String, N?, Look)] = [
      ("a second field", N([first(), second()]),
       .init(seen: away, read: snapshot, readByQuery: false, counted: .full, shared: twoWithPlace)),
      ("two fields and no focus", N([first(), unfocused]),
       .init(seen: away, read: query, readByQuery: true, counted: .partial(.noFocus), shared: twoWithPlace)),
      ("two fields, the focus in one, then a node that does not cast", N([first(), second(), stop]),
       .init(seen: away, read: snapshot, readByQuery: false, counted: .partial(.early), shared: twoWithPlace)),
      ("two fields, then a node that does not cast, no focus read", N([first(), unfocused, stop, second()]),
       .init(seen: away, read: query, readByQuery: true, counted: .partial(.early), shared: twoWithPlace)),
      ("the second field's own child does not cast", N([first(), N(id: "twin", type: 49, frame: low, [stop])]),
       .init(seen: away, read: query, readByQuery: true, counted: .partial(.early), shared: twoWithPlace)),
      ("the focus in another element", N([first(), other]),
       .init(seen: away, read: .of(other.raw), readByQuery: false, counted: .full)),
      ("no snapshot", nil, held(.failed)),
      ("one field and no focus", N([unfocused]), held(.noFocus)),
      ("one field, then a node that does not cast", N([second(), stop]), held(.early)),
    ]
    for (name, root, want) in rows {
      let q = byQuery(focused, root, id: "twin", at: inTop)
      XCTAssertEqual(q.look, want, name)
      XCTAssertEqual(q.roots, 1, name)
    }
    XCTAssertEqual(rows.count, 9)
    // the place in the frame the query read
    let kept = byQuery(focused, N([first(), unfocused]), id: "twin", at: inLow).look
    XCTAssertEqual(kept, .init(seen: .inBox, read: query, readByQuery: true, counted: .partial(.noFocus)))
  }

  func testAFocusFoundUnderTheNameStandsWhenTheWalkStopsLater() {
    let input = N(type: 49, frame: top, value: "b-zq", focused: true)
    let stop = N(id: "x", casts: false)
    let root = N([N(id: "box", [input]), stop])
    let want = Look(
      seen: .inTarget, read: .of(input.raw), readByQuery: false, counted: .partial(.early))
    XCTAssertEqual(look(root, id: "box", at: off), want)
    XCTAssertEqual(byQuery(input, root, id: "box", at: off).look, want)
    XCTAssertEqual(look(N([N(id: "box", [first("p"), input]), stop]), id: "box", at: off).shared, twoWithPlace)
    XCTAssertEqual(look(N([N(id: "box", [first("p")]), input, stop]), id: "box", at: off).notMade, .nodeDidNotCast)
  }

  func testTheLineSaysHowMuchWasCounted() {
    let stop = N(id: "x", casts: false)
    let lines: [(N?, String)] = [
      (N([first(), second()]), "by=snapshot seen=elsewhere snapMs=7 count=full why=-"),
      (N([second()]), "by=snapshot seen=in snapMs=7 count=full why=-"),
      (N([second(), stop]), "by=query seen=in snapMs=7 count=partial why=early"),
      (N([first()]), "by=query seen=in snapMs=7 count=partial why=noFocus"),
      (nil, "by=query seen=in snapMs=7 count=partial why=failed"),
    ]
    for (root, want) in lines {
      let l = byQuery(second(), root, id: "twin", at: inTop).look
      XCTAssertEqual(
        FocusInTarget.madeLine(ms: 12, snapMs: 7, l), "smix-runner: fill-focus-look ms=12 \(want)")
    }
    XCTAssertEqual(lines.count, 5)
  }

  // the whole sequence: what is sent, and what the refusal says

  private let verbs: [(FillSequence.Route, [String])] = [
    (.fill, ["look", "deletes(8)", "read", "text", "read", "read"]), (.clear, ["look", "deletes(8)", "read"]),
    (.inputText, ["look", "text", "read", "read"]),
  ]

  private func run(_ route: FillSequence.Route, _ s: FillStandIn, at: [Double]?, keyEvents: Bool = false) async -> FillSequence.Answer {
    let ask = FillSequence.Ask(
      text: route == .clear ? "" : "ada", readInterval: 0.5, tapped: tapped("twin", nil, at), focusBound: 6,
      keyEvents: keyEvents)
    switch route {
    case .fill: return await FillSequence.fill(ask, s.steps)
    case .clear: return await FillSequence.clear(ask, s.steps)
    case .inputText: return await FillSequence.type(ask, s.steps)
    }
  }

  func testNoKeyIsSentWhereTheNameIsSharedAndThePlaceDoesNotAgree() async {
    let places: [([Double]?, String)] = [
      (inTop, "2 fields carry the name that was tapped, so the place of the tap decides and the focused field does not hold it"),
      (nil, "2 fields carry the name that was tapped, and the request sent no place, so nothing tells them apart"),
    ]
    var rows = 0
    for (route, _) in verbs {
      for (at, clause) in places {
        for t in twins {
          let s = FillStandIn("b-zq")
          s.lookScript = { _ in self.byQuery(t.focused, t.root, id: t.id, label: t.label, at: at).look }
          let a = await run(route, s, at: at)
          let row = "\(route) \(t.row)"
          XCTAssertEqual(Set(s.log), ["look"], row)
          XCTAssertEqual(s.value, "b-zq", row)
          XCTAssertGreaterThanOrEqual(a.waitedMs, 6000, row)
          XCTAssertEqual(
            a.kind,
            .focusNotInTarget(focused: .of(t.focused.raw), tappedTakesText: true, tappedSeen: true), row)
          let body = FillSequence.body(a, route: route, stages: nil) ?? ""
          XCTAssertTrue(body.contains("not in what was tapped; \(clause)\""), body)
          XCTAssertTrue(body.contains(#""sharedName":true"#), body)
          rows += 1
        }
      }
    }
    XCTAssertEqual(rows, 24)
  }

  func testTheKeysGoWhereThePlaceOfTheTapAgrees() async {
    for (route, log) in verbs {
      let s = FillStandIn("b-zq")
      s.identifier = "twin"
      s.frame = low
      s.lookScript = { _ in self.byQuery(self.second(), N([self.first(), self.second()]), id: "twin", at: self.inLow).look }
      let a = await run(route, s, at: inLow)
      XCTAssertEqual(s.log, log, "\(route)")
      XCTAssertEqual(a.kind, route == .clear ? .cleared : .matched, "\(route)")
      XCTAssertEqual(a.focusJudged, "inBox", "\(route)")
      let body = FillSequence.body(a, route: route, stages: nil) ?? ""
      XCTAssertFalse(body.contains("sharedName"), body)
    }
    XCTAssertEqual(verbs.count, 3)
  }

  func testKeysSentByTheFlagAreNotToldAsReadInTheField() async {
    for (route, _) in verbs {
      let s = FillStandIn("b-zq")
      s.lookScript = { _ in self.byQuery(self.second(), N([self.first(), self.second()]), id: "twin", at: self.inTop).look }
      let a = await run(route, s, at: inTop, keyEvents: true)
      XCTAssertEqual(s.looks, 1, "\(route)")
      XCTAssertGreaterThan(s.log.count, 1, "\(route)")
      let body = FillSequence.body(a, route: route, stages: nil) ?? ""
      XCTAssertTrue(body.contains(#""unreadBecause":"focus_not_judged""#), body)
      XCTAssertFalse(body.contains("sharedName"), body)
    }
    XCTAssertEqual(verbs.count, 3)
  }

  func testARefusalForAnotherReasonDoesNotSayTheNameIsShared() async {
    let s = FillStandIn("b-zq")
    s.lookScript = {
      $0 == 0 ? self.byQuery(self.second(), N([self.first(), self.second()]), id: "twin", at: self.inTop).look
        : FillStandIn.elsewhere
    }
    let a = await run(.fill, s, at: inTop)
    XCTAssertGreaterThan(s.looks, 1)
    XCTAssertNil(a.shared)
    let body = FillSequence.body(a, route: .fill, stages: nil) ?? ""
    XCTAssertTrue(body.contains("focus_not_in_target"), body)
    XCTAssertFalse(body.contains("sharedName"), body)
  }
}

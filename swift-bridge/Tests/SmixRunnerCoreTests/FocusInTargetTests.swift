import XCTest

@testable import SmixRunnerCore

/// Where the focus is relative to what was tapped, read in one snapshot.
final class FocusInTargetTests: XCTestCase {
  private typealias N = StandInNode
  private let top: [Double] = [0, 100, 300, 40]
  private let low: [Double] = [0, 400, 300, 40]

  private func look(_ root: N, id: String? = nil, label: String? = nil, _ asked: N.Asked = .init())
    -> FocusInTarget.Look
  {
    FocusInTarget.look(in: root, tapped: .init(identifier: id, label: label), N.reader(asked))
  }

  private func seen(_ root: N, id: String? = nil, label: String? = nil) -> FocusInTarget.Seen {
    look(root, id: id, label: label).seen
  }

  // T7
  func testWhereTheFocusIsRelativeToWhatWasTapped() {
    let field = N(id: "email", type: 49, frame: top, value: "a", focused: true)
    let one = N([N(label: "Title", type: 48), field])
    let heading = N(label: "Name", type: 48, frame: top)
    let table: [(row: String, holds: () -> Bool)] = [
      ("1", { self.seen(one, id: "email") == .inTarget }),
      // the input lies outside the wrapper's frame, so only its ancestry makes it `in`
      ("2", {
        self.seen(N([N(id: "w", frame: [0, 100, 300, 60], [N([N(type: 49, frame: self.low, focused: true)])])]),
                  id: "w") == .inTarget
      }),
      ("3", {
        self.seen(N([N(id: "w", frame: [0, 100, 300, 60]), N(type: 49, frame: [10, 110, 200, 40], focused: true)]),
                  id: "w") == .inTarget
      }),
      ("4", {
        self.seen(N([heading, N(id: "other", type: 49, frame: [0, 400, 300, 40], focused: true)]), label: "Name")
          == .elsewhere(tappedTakesText: false)
      }),
      ("5", {
        self.seen(N([N(id: "a", type: 49, frame: self.top), N(id: "b", type: 49, frame: self.low, focused: true)]),
                  id: "a") == .elsewhere(tappedTakesText: true)
      }),
      ("6", {
        let l = self.look(N([N(id: "a", type: 49)]), id: "a")
        return l.seen == .noFocusSeen && !l.read.present
      }),
      ("7", {
        self.seen(N([heading, N(type: 49, frame: self.low, focused: true)]), label: "Name")
          == .elsewhere(tappedTakesText: false)
      }),
      ("7", { self.seen(N([heading, N(label: "Email", type: 49, frame: self.low, focused: true)]), label: "Email") == .inTarget }),
      ("8", {
        self.seen(N([N(id: "x", type: 49, frame: self.top), N(id: "x", type: 49, frame: self.low, focused: true)]),
                  id: "x") == .elsewhere(tappedTakesText: true)
      }),
      ("8", {
        self.seen(N([N(id: "x", type: 49, frame: self.top), N(id: "x", type: 49, frame: [0, 200, 300, 40]),
                     N(id: "c", type: 49, frame: self.low, focused: true)]), id: "x")
          == .elsewhere(tappedTakesText: true)
      }),
      ("9", { self.seen(N([N(id: "c", type: 49, focused: true)]), id: "gone") == .tappedNotSeen }),
      ("10a", {
        self.seen(N([N(id: "other", label: "Email", type: 49, focused: true)]), id: "email", label: "Email")
          == .tappedNotSeen
      }),
      ("10b", { self.tenB(withA: true) == .elsewhere(tappedTakesText: true) }),
      ("10c", { self.tenB(withA: false) == .tappedNotSeen }),
      ("11", {
        let l = self.look(N([N(id: "a", type: 49, frame: self.top, focused: true),
                             N(id: "b", type: 49, frame: self.low, focused: true)]), id: "a")
        return l.seen == .inTarget && l.read.identifier == "a"
      }),
      ("12", { self.seen(N([N(id: "f", type: 49, frame: [0, -180, 300, 40], focused: true)]), id: "f") == .inTarget }),
      ("13", { !FocusInTarget.carries(identifier: "", label: "", .init(identifier: "a", label: nil)) }),
      ("13", {
        [FocusInTarget.Tapped(identifier: "a", label: nil), .init(identifier: nil, label: "b"),
         .init(identifier: "", label: ""), .init(identifier: nil, label: "")]
          .allSatisfy { !FocusInTarget.carries(identifier: "", label: "", $0) }
      }),
      ("14", {
        let l = self.look(one, id: "email")
        return l.read == TextLanded.Read.of(field.raw) && l.read.type == "textField"
      }),
    ]
    XCTAssertEqual(table.count, 19)
    XCTAssertEqual(Set(table.map { $0.row.prefix(2).filter(\.isNumber) }).count, 14)
    for (row, holds) in table { XCTAssertTrue(holds(), "row \(row)") }
  }

  /// Field A has the tapped identifier and label; B has the label only and the focus.
  private func tenB(withA: Bool) -> FocusInTarget.Seen {
    let a = N(id: "email", label: "Email", type: 49, frame: top)
    let b = N(label: "Email", type: 49, frame: low, focused: true)
    let asked = N.Asked()
    let l = look(N(withA ? [a, b] : [b]), id: "email", label: "Email", asked)
    XCTAssertEqual(asked.count["label"] ?? 0, 0, "label asked with an identifier sent")
    return l.seen
  }

  func testTheLookReadsEachNodeOnce() {
    let nodes = (1...39).map { i in
      N(id: "n\(i)", type: i == 9 ? 49 : 1, frame: top, value: i == 9 ? "a" : nil, focused: i == 9)
    }
    let root = N(id: "root", nodes)
    let asked = N.Asked()
    XCTAssertEqual(look(root, id: "n9", asked).seen, .inTarget)
    XCTAssertEqual(asked.count["hasKeyboardFocus"], 10)
    XCTAssertEqual(asked.count["identifier"], 40)
    XCTAssertEqual(asked.count["children"], 40)
    XCTAssertEqual(asked.count["frame"], 1)
    XCTAssertEqual(asked.nodes.count, 40)
    XCTAssertEqual(nodes.count + 1, 40)
  }

  // T1: the look by query
  private final class Calls { var root = 0 }

  private func byQuery(
    _ focused: TextLanded.RawField?, root: N?, id: String? = nil, label: String? = nil,
    point: [Double]? = nil, at: [Double]? = nil, _ calls: Calls
  ) -> FocusInTarget.Look {
    FocusInTarget.lookByQuery(
      tapped: .init(identifier: id, label: label, point: point), at: at,
      .init(focused: { focused.map { .read($0) } ?? .notFound }, root: { calls.root += 1; return root }), N.reader())
  }

  func testTheLookByQueryJudgesAndReadsOneElement() {
    // what the query reads first, and the element the snapshot then holds the focus in
    let b = N(id: "b", type: 49, frame: [0, 600, 300, 40], value: "bbb", focused: true)
    let a = N(id: "inner", type: 49, frame: [10, 110, 200, 40], value: "aaa", focused: true)
    let underW = N([N(id: "w", frame: [0, 100, 300, 60], [a])])
    let other = N(id: "other", type: 49, frame: low, value: "zq", focused: true)
    let p: [Double] = [0.5, 0.5]
    let inTop: [Double] = [150, 120]
    let rows: [(String, FocusInTarget.Look, FocusInTarget.Look, Int)] = {
      var r: [(String, FocusInTarget.Look, FocusInTarget.Look, Int)] = []
      func row(_ name: String, _ want: FocusInTarget.Look, _ roots: Int,
               _ got: (Calls) -> FocusInTarget.Look) {
        let c = Calls()
        r.append((name, got(c), want, c.root))
        XCTAssertEqual(c.root, roots, name)
      }
      row("1 query read B, snapshot focus A under the carrier: in, with A's read",
          .init(seen: .inTarget, read: .of(a.raw), readByQuery: false, counted: .full), 1) {
        self.byQuery(b.raw, root: underW, id: "w", $0) }
      row("1 no focused element", .init(seen: .noFocusSeen, read: .absent, readByQuery: true), 0) {
        self.byQuery(nil, root: underW, id: "w", $0) }
      row("2 the focused element carries the name and the snapshot failed",
          .init(seen: .inTarget, read: .of(a.raw), readByQuery: true, counted: .partial(.failed)), 1) {
        self.byQuery(a.raw, root: nil, id: "inner", $0) }
      row("2 the focused element carries the name and no other does",
          .init(seen: .inTarget, read: .of(a.raw), readByQuery: false, counted: .full), 1) {
        self.byQuery(a.raw, root: underW, id: "inner", $0) }
      row("3 a point and no name, the frame holds it", .init(seen: .inBox, read: .of(a.raw), readByQuery: true), 0) {
        self.byQuery(a.raw, root: underW, point: p, at: inTop, $0) }
      row("3 a point and no name, the frame misses it",
          .init(seen: .elsewhere(tappedTakesText: false), read: .of(b.raw), readByQuery: true), 0) {
        self.byQuery(b.raw, root: underW, point: p, at: inTop, $0) }
      row("4 snapshot failed", .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .rootSnapshotFailed,
                                        counted: .partial(.failed)), 1) {
        self.byQuery(b.raw, root: nil, id: "w", $0) }
      row("4 a node did not cast",
          .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast,
                counted: .partial(.early)), 1) {
        self.byQuery(b.raw, root: N([N(id: "x", casts: false), N(id: "w")]), id: "w", $0) }
      row("4 the snapshot holds no focus",
          .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .snapshotLostFocus,
                counted: .partial(.noFocus)), 1) {
        self.byQuery(b.raw, root: N([N(id: "w")]), id: "w", $0) }
      row("5 carriers, the focus in none: the point is not compared",
          .init(seen: .elsewhere(tappedTakesText: false), read: .of(other.raw), readByQuery: false, counted: .full), 1) {
        self.byQuery(b.raw, root: N([N(label: "Name", type: 48, frame: self.top), other]), label: "Name",
                     point: p, at: [150, 420], $0) }
      row("5 no carrier, the focused frame holds the point",
          .init(seen: .inBox, read: .of(other.raw), readByQuery: false, counted: .full), 1) {
        self.byQuery(b.raw, root: N([other]), id: "gone", point: p, at: [150, 420], $0) }
      row("5 no carrier, the focused frame misses the point",
          .init(seen: .tappedNotSeen, read: .of(other.raw), readByQuery: false, counted: .full), 1) {
        self.byQuery(b.raw, root: N([other]), id: "gone", point: p, at: inTop, $0) }
      return r
    }()
    XCTAssertEqual(rows.count, 12)
    for (name, got, want, _) in rows { XCTAssertEqual(got, want, name) }
    XCTAssertEqual(rows.map(\.3).reduce(0, +), 9)
  }

  func testAPointIsPlacedInTheAppsFrameAsATapPlacesIt() {
    XCTAssertEqual(FocusInTarget.place([0.5, 0.25], in: [0, 0, 400, 800]), [200, 200])
    XCTAssertEqual(FocusInTarget.place([0, 1], in: [10, 20, 400, 800]), [10, 820])
    XCTAssertNil(FocusInTarget.place([0.5, 0.5], in: [0, 0, 0, 800]))
    XCTAssertTrue(FocusInTarget.holds([0, 100, 300, 40], [300, 140]))
    XCTAssertFalse(FocusInTarget.holds([0, 100, 300, 40], [300.5, 120]))
    XCTAssertFalse(FocusInTarget.holds([0, 100, 300, 40], [150, 99]))
  }

  // T7n
  func testALookThatWasNotMadeSaysSoOnItsOwnLine() {
    let p = "smix-runner: fill-focus-look not made"
    XCTAssertEqual(FocusInTarget.LookNotMade.allCases.count, 6)
    let raw = N(id: "f", type: 49, focused: true).raw
    let lines: [(FocusInTarget.Look, String?)] = [
      (FocusInTarget.notMade(.appNotInFront), "\(p) (app not in front): answered noFocusSeen"),
      (FocusInTarget.notMade(.snapshotFailed), "\(p) (snapshot failed): answered noFocusSeen"),
      (FocusInTarget.notMade(.guardCaught), "\(p) (guard caught): answered noFocusSeen"),
      (.init(seen: .tappedNotSeen, read: .of(raw), readByQuery: true, notMade: .rootSnapshotFailed),
       "\(p) (root snapshot failed): answered tappedNotSeen"),
      (.init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast),
       "\(p) (node did not cast): answered noFocusSeen"),
      (.init(seen: .tappedNotSeen, read: .of(raw), readByQuery: true, notMade: .nodeDidNotCast),
       "\(p) (node did not cast): answered tappedNotSeen"),
      (look(N([N(id: "a")]), id: "a"), nil),
    ]
    XCTAssertEqual(lines.count, 7)
    for (l, want) in lines { XCTAssertEqual(FocusInTarget.notMadeLine(l), want) }
    // (b)
    for reason in [FocusInTarget.LookNotMade.appNotInFront, .snapshotFailed, .guardCaught] {
      let l = FocusInTarget.notMade(reason)
      XCTAssertEqual(l.seen, .noFocusSeen)
      XCTAssertFalse(l.read.present)
      XCTAssertFalse(l.readByQuery)
      XCTAssertEqual(l.notMade, reason)
    }
    // (c) the walk ends at a node that does not cast
    func five(castsThird: Bool) -> N {
      N(id: "1", [N(id: "2"), N(id: "3", casts: castsThird), N(id: "4"), N(id: "f", type: 49, focused: true)])
    }
    let asked = N.Asked()
    let ended = look(five(castsThird: false), id: "f", asked)
    XCTAssertEqual(ended, .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast,
                                counted: .partial(.early)))
    XCTAssertEqual(asked.count["casts"], 3)
    XCTAssertEqual(asked.count["hasKeyboardFocus"], 2)
    let all = N.Asked()
    let made = look(five(castsThird: true), id: "f", all)
    XCTAssertEqual(made.seen, .inTarget)
    XCTAssertNil(made.notMade)
    XCTAssertEqual(all.count["casts"], 5)
    // (e) the line of every look that was made, in the shape the device measurement reads
    let lines2: [(FocusInTarget.Look, String?)] = [
      (.init(seen: .inBox, read: .of(raw), readByQuery: true, counted: .full),
       "smix-runner: fill-focus-look ms=12 by=query seen=inBox snapMs=7 count=full why=-"),
      (.init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .rootSnapshotFailed,
             counted: .partial(.failed)),
       "smix-runner: fill-focus-look ms=12 by=snapshot seen=noFocusSeen snapMs=7 count=partial why=failed"),
      (FocusInTarget.notMade(.appNotInFront), nil), (FocusInTarget.notMade(.guardCaught), nil),
      (FocusInTarget.notMade(.snapshotFailed), nil),
    ]
    XCTAssertEqual(lines2.count, 5)
    for (l, want) in lines2 { XCTAssertEqual(FocusInTarget.madeLine(ms: 12, snapMs: 7, l), want) }
    // (d) the query form: a look whose snapshot held no focus says so
    let lost = byQuery(raw, root: N([N(id: "w")]), id: "w", Calls())
    XCTAssertEqual(FocusInTarget.notMadeLine(lost), "\(p) (snapshot held no focus): answered noFocusSeen")
  }
}

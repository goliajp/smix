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
                  id: "x") == .inTarget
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

  func testTheUsualLookReadsNoNodeAfterTheFocusedOne() {
    let nodes = (1...39).map { i in
      N(id: "n\(i)", type: i == 9 ? 49 : 1, frame: top, value: i == 9 ? "a" : nil, focused: i == 9)
    }
    let root = N(id: "root", nodes)
    let asked = N.Asked()
    XCTAssertEqual(look(root, id: "n9", asked).seen, .inTarget)
    XCTAssertEqual(asked.count["hasKeyboardFocus"], 10)
    XCTAssertEqual(asked.count["identifier"], 10)
    XCTAssertEqual(asked.count["frame"], 1)
    XCTAssertEqual(asked.nodes.count, 10)
    XCTAssertEqual(nodes.count + 1, 40)
  }

  // T7q
  private final class Calls { var carrier = 0; var root = 0 }

  private func byQuery(
    _ focused: TextLanded.RawField?, holds: Bool = false, root: N?, id: String? = nil,
    label: String? = nil, _ calls: Calls
  ) -> FocusInTarget.Look {
    FocusInTarget.lookByQuery(
      tapped: .init(identifier: id, label: label),
      .init(focused: { focused }, carrierHoldsFocus: { calls.carrier += 1; return holds },
            root: { calls.root += 1; return root }),
      N.reader())
  }

  func testTheLookByQueryAsksTheSnapshotOnlyWhenTheQueriesDoNotSayIn() {
    let input = N(id: "inner", type: 49, frame: [10, 110, 200, 40], value: "a", focused: true)
    let other = N(id: "other", type: 49, frame: low, focused: true)
    let headingTree = N([N(label: "Name", type: 48, frame: top), other])
    let rows: [(String, TextLanded.RawField?, Bool, N?, String?, String?, FocusInTarget.Seen, [Int])] = [
      ("a", input.raw, false, nil, "inner", nil, .inTarget, [0, 0]),
      ("b", input.raw, true, nil, "w", nil, .inTarget, [1, 0]),
      ("c", input.raw, false, N([N(id: "w", frame: [0, 100, 300, 60]), input]), "w", nil, .inTarget, [1, 1]),
      ("d", other.raw, false, headingTree, nil, "Name", .elsewhere(tappedTakesText: false), [1, 1]),
      ("e", nil, false, nil, "w", nil, .noFocusSeen, [0, 0]),
      ("f", input.raw, false, nil, "w", nil, .tappedNotSeen, [1, 1]),
      ("g", input.raw, false, N([N(id: "w")]), "w", nil, .tappedNotSeen, [1, 1]),
    ]
    XCTAssertEqual(rows.count + 1, 8)
    var byQueryTrue = 0
    for (name, focused, holds, root, id, label, want, calls) in rows {
      let c = Calls()
      let l = byQuery(focused, holds: holds, root: root, id: id, label: label, c)
      XCTAssertEqual(l.seen, want, name)
      XCTAssertEqual([c.carrier, c.root], calls, name)
      if let focused { XCTAssertEqual(l.read, .of(focused), name) } else { XCTAssertFalse(l.read.present, name) }
      if l.readByQuery { byQueryTrue += 1 }
    }
    XCTAssertEqual(byQueryTrue, 7)
    XCTAssertFalse(look(N([input]), id: "inner").readByQuery)
    // (h)
    let both = FocusInTarget.carrierPredicate(.init(identifier: "email", label: "Email"))
    XCTAssertEqual(both.format, "identifier == %@")
    XCTAssertEqual(both.argument, "email")
    XCTAssertEqual(both.format.components(separatedBy: "label").count - 1, 0)
    let labelOnly = FocusInTarget.carrierPredicate(.init(identifier: nil, label: "Email"))
    XCTAssertEqual(labelOnly.format, "identifier == \"\" AND label == %@")
    XCTAssertEqual(labelOnly.argument, "Email")
  }

  // T7n
  func testALookThatWasNotMadeSaysSoOnItsOwnLine() {
    let p = "smix-runner: fill-focus-look not made"
    XCTAssertEqual(FocusInTarget.LookNotMade.allCases.count, 5)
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
    XCTAssertEqual(ended, .init(seen: .noFocusSeen, read: .absent, readByQuery: false, notMade: .nodeDidNotCast))
    XCTAssertEqual(asked.count["casts"], 3)
    XCTAssertEqual(asked.count["hasKeyboardFocus"], 2)
    let all = N.Asked()
    let made = look(five(castsThird: true), id: "f", all)
    XCTAssertEqual(made.seen, .inTarget)
    XCTAssertNil(made.notMade)
    XCTAssertEqual(all.count["casts"], 5)
    // (d) the query form
    let c = Calls()
    let noRoot = byQuery(raw, root: nil, id: "w", c)
    XCTAssertEqual(noRoot, .init(seen: .tappedNotSeen, read: .of(raw), readByQuery: true, notMade: .rootSnapshotFailed))
    let badNode = byQuery(raw, root: N([N(id: "x", casts: false), N(id: "w")]), id: "w", c)
    XCTAssertEqual(badNode, .init(seen: .tappedNotSeen, read: .of(raw), readByQuery: true, notMade: .nodeDidNotCast))
    let shownNoFocus = byQuery(raw, root: N([N(id: "w")]), id: "w", c)
    XCTAssertEqual(shownNoFocus.seen, .tappedNotSeen)
    XCTAssertNil(shownNoFocus.notMade)
  }
}

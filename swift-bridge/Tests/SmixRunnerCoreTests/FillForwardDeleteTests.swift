import XCTest

@testable import SmixRunnerCore

/// The second clear of a field whose caret the tap put inside its text.
final class FillForwardDeleteTests: XCTestCase {
  private enum Op: CaseIterable { case fill, clear }

  private func run(_ op: Op, _ s: FillStandIn) async -> FillSequence.Answer {
    switch op {
    case .fill: return await FillSequence.fill(.init(text: "ada"), s.steps)
    case .clear: return await FillSequence.clear(.init(text: ""), s.steps)
    }
  }

  private func keys(_ s: FillStandIn) -> [String] {
    s.log.filter { $0.hasPrefix("deletes") || $0.hasPrefix("forward") }
  }

  private func emptied(_ op: Op, _ a: FillSequence.Answer, _ s: FillStandIn, _ row: String) {
    XCTAssertEqual(a.kind, op == .fill ? .matched : .cleared, row)
    XCTAssertEqual(s.value, op == .fill ? "ada" : "", row)
    XCTAssertEqual(s.textSends, op == .fill ? 1 : 0, row)
  }

  func testTheRestAfterACaretInsideTheTextIsDeletedForward() async {
    var rows = 0
    for op in Op.allCases {
      for (before, after) in [("keep-", "me-zq"), ("the start of the field, then ", "the middle of this field")] {
        let s = FillStandIn(before + after)
        s.afterCaret = after.count
        let a = await run(op, s)
        let row = "\(op) \(after)"
        let rest = after.count + 4
        XCTAssertEqual(keys(s), ["deletes(\(before.count + after.count + 4))", "deletes(\(rest))", "forward(\(rest))"], row)
        emptied(op, a, s, row)
        XCTAssertEqual(a.clears, 2, row)
        XCTAssertTrue(a.forwardSent, row)
        XCTAssertEqual(a.beforeText, before + after, row)
        let end = FillSequence.logLines(a, route: op == .fill ? .fill : .clear, request: 1).last ?? ""
        XCTAssertTrue(end.hasSuffix("clears=2 first=text result=empty-string forward=true"), end)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 4)
  }

  func testAFieldTheFirstRunEmptiesGetsTodaysKeys() async {
    for op in Op.allCases {
      let s = FillStandIn("zq-held")
      let a = await run(op, s)
      XCTAssertEqual(Array(s.log.prefix(3)), ["read", "deletes(11)", "read"], "\(op)")
      XCTAssertEqual(keys(s), ["deletes(11)"], "\(op)")
      XCTAssertFalse(a.forwardSent, "\(op)")
      emptied(op, a, s, "\(op)")
    }
  }

  // a rest before the caret: the first run's keys were partly lost
  func testARestBeforeTheCaretIsDeletedBackward() async {
    for op in Op.allCases {
      let s = FillStandIn("zq-held")
      var first = true
      s.deleteTakes = { text, n in
        defer { first = false }
        return String(text.dropLast(first ? 3 : n))
      }
      let a = await run(op, s)
      XCTAssertEqual(keys(s), ["deletes(11)", "deletes(8)", "forward(8)"], "\(op)")
      emptied(op, a, s, "\(op)")
    }
  }

  func testAFieldTheFirstRunDidNotShortenGetsNoForwardRun() async {
    for op in Op.allCases {
      let late = FillStandIn("zq-held", deletesTakeFrom: 2)
      let a = await run(op, late)
      XCTAssertEqual(keys(late), ["deletes(11)", "deletes(11)"], "\(op)")
      XCTAssertFalse(a.forwardSent, "\(op)")
      emptied(op, a, late, "\(op)")
      let stuck = FillStandIn("zq-held", deletesTakeFrom: 99)
      let b = await run(op, stuck)
      XCTAssertEqual(keys(stuck), ["deletes(11)", "deletes(11)"], "\(op)")
      XCTAssertEqual(b.kind, .fieldNotEmpty(remains: "zq-held"), "\(op)")
      XCTAssertEqual(stuck.textSends, 0, "\(op)")
    }
  }

  func testNoSecondRunGoesWhereTheFocusIsNotTheClearedField() async {
    var rows = 0
    for op in Op.allCases {
      for masked in [false, true] {
        let id = masked ? "pin" : "email"
        let elsewhere = [
          FillStandIn.otherRead("me-zq"), .absent,
          FillStandIn("").read("me-zq", identifier: masked ? "email" : "pin", type: masked ? 49 : 50),
        ]
        for read in elsewhere {
          let s2 = FillStandIn("keep-me-zq")
          s2.identifier = id
          s2.masked = masked
          s2.afterCaret = 5
          s2.readOverride = { $0 == 0 ? nil : read }
          let a = await run(op, s2)
          let row = "\(op) masked \(masked) \(read.identifier)"
          XCTAssertEqual(keys(s2), ["deletes(14)"], row)
          XCTAssertEqual(s2.value, "me-zq", row)
          XCTAssertEqual(s2.textSends, 0, row)
          XCTAssertFalse(a.forwardSent, row)
          rows += 1
        }
      }
    }
    XCTAssertEqual(rows, 12)
  }

  func testNoForwardRunGoesWhereTheBackwardRunMovedTheFocus() async {
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.afterCaret = 5
      var backwardRuns = 0
      s.deleteTakes = { [unowned s] text, n in
        backwardRuns += 1
        if backwardRuns == 2 { s.other = "zq-other" }
        return String(text.dropLast(n))
      }
      let a = await run(op, s)
      XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], "\(op)")
      XCTAssertEqual(s.log.suffix(2), ["deletes(9)", "read"], "\(op)")
      XCTAssertEqual(s.other, "zq-other", "\(op)")
      XCTAssertEqual(s.textSends, 0, "\(op)")
      XCTAssertFalse(a.forwardSent, "\(op)")
      XCTAssertEqual(a.clears, 2, "\(op)")
      XCTAssertEqual(a.clearResult, .notRead, "\(op)")
    }
  }

  // a secure field's read gives one mark per character: the lengths decide as in any field
  func testASecureFieldIsClearedBothWaysByItsLengths() async {
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.identifier = "pin"
      s.masked = true
      s.afterCaret = 5
      let a = await run(op, s)
      XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)", "forward(9)"], "\(op)")
      XCTAssertTrue(a.masked, "\(op)")
      emptied(op, a, s, "\(op)")
    }
  }

  func testSecondRuns() {
    let both = FillSequence.secondRuns(firstLength: 10, lastLength: 5, deletes: 9)
    XCTAssertEqual(both.map(\.count), [9, 9])
    XCTAssertEqual(both.map(\.key), [.backward, .forward])
    for last in [10, 11] {
      let one = FillSequence.secondRuns(firstLength: 10, lastLength: last, deletes: last + 4)
      XCTAssertEqual(one.map(\.count), [last + 4])
      XCTAssertEqual(one.map(\.key), [.backward])
    }
  }
}

import XCTest

@testable import SmixRunnerCore

/// The clear of a field whose caret the request's own tap put inside its
/// text: backward runs, with a tap again at the same place in the field
/// between them while each run makes the field shorter.
final class FillRetapTests: XCTestCase {
  private enum Op: CaseIterable { case fill, clear }

  /// app frame [0, 0, 400, 800]: (240, 120), inside the field's frame
  /// [0, 100, 300, 40] at (0.8, 0.5) of it
  private static let inField: [Double] = [0.6, 0.15]
  /// (240, 40): above the field
  private static let aboveField: [Double] = [0.6, 0.05]

  private func run(_ op: Op, _ s: FillStandIn, point: [Double]? = inField, identifier: String = "email")
    async -> FillSequence.Answer
  {
    let tapped = point.map { FocusInTarget.Tapped(identifier: identifier, label: nil, point: $0) }
    switch op {
    case .fill:
      return await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), s.steps)
    case .clear:
      return await FillSequence.clear(.init(text: "", tapped: tapped, focusBound: 6), s.steps)
    }
  }

  private func keys(_ s: FillStandIn) -> [String] {
    s.log.filter { $0.hasPrefix("deletes") || $0.hasPrefix("tap") }
  }

  private func emptied(_ op: Op, _ a: FillSequence.Answer, _ s: FillStandIn, _ row: String) {
    XCTAssertEqual(a.kind, op == .fill ? .matched : .cleared, row)
    XCTAssertEqual(s.value, op == .fill ? "ada" : "", row)
    XCTAssertEqual(s.textSends, op == .fill ? 1 : 0, row)
  }

  private func end(_ op: Op, _ a: FillSequence.Answer) -> String {
    FillSequence.logLines(a, route: op == .fill ? .fill : .clear, request: 1).last ?? ""
  }

  func testAFieldTheFirstRunEmptiesGetsTodaysKeys() async {
    var rows = 0
    for op in Op.allCases {
      for point in [Self.inField, nil] {
        let s = FillStandIn("zq-held")
        let a = await run(op, s, point: point)
        let row = "\(op) \(String(describing: point))"
        let opening = point == nil ? ["read", "deletes(11)", "read"] : ["look", "deletes(11)", "read"]
        XCTAssertEqual(Array(s.log.prefix(3)), opening, row)
        XCTAssertEqual(keys(s), ["deletes(11)"], row)
        XCTAssertEqual(s.appFrameReads + s.retapLooks, 0, row)
        XCTAssertEqual(a.retaps, 0, row)
        XCTAssertEqual(a.clears, 1, row)
        XCTAssertTrue(end(op, a).hasSuffix("clears=1 first=text result=empty-string retaps=0"), end(op, a))
        emptied(op, a, s, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 4)
  }

  func testTheRestIsTappedAgainWhereTheFieldIsNow() async {
    var rows = 0
    for op in Op.allCases {
      for (before, after) in [("keep-", "me-zq"), ("the start of the field, then ", "the middle of this field")] {
        let s = FillStandIn(before + after)
        s.afterCaret = after.count
        var runs = 0
        s.deleteTakes = { [unowned s] text, n in
          runs += 1
          // the keyboard moved the field between the first tap and the second
          if runs == 1 { s.frame = [0, 300, 300, 40] }
          return String(text.dropLast(n))
        }
        let a = await run(op, s)
        let row = "\(op) \(after)"
        XCTAssertEqual(
          keys(s), ["deletes(\(before.count + after.count + 4))", "tap(0.60,0.40)", "deletes(\(after.count + 4))"], row)
        XCTAssertEqual(s.log.filter { $0.hasPrefix("tap") }.count, 1, row)
        emptied(op, a, s, row)
        XCTAssertEqual(a.clears, 2, row)
        XCTAssertEqual(a.retaps, 1, row)
        XCTAssertEqual(s.appFrameReads, 1, row)
        XCTAssertEqual(a.beforeText, before + after, row)
        XCTAssertEqual(s.tapTimes.count, 1, row)
        if let tap = s.tapTimes.first, let run = s.deleteTimes.first {
          XCTAssertGreaterThanOrEqual(tap - run, FillSequence.nextRunAfter, row)
        }
        XCTAssertGreaterThan(FillSequence.nextRunAfter, 0.35)
        XCTAssertTrue(end(op, a).hasSuffix("clears=2 first=text result=empty-string retaps=1"), end(op, a))
        XCTAssertTrue(
          FillSequence.logLines(a, route: .fill, request: 1).contains { $0.contains("decision=tapAgain cover=none point=[") }, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 4)
  }

  func testEveryRunThatShortensTheFieldIsFollowedByAnotherTap() async {
    for op in Op.allCases {
      let s = FillStandIn("the start of the field, then the middle of this field")
      s.afterCaret = 24
      s.tapLeaves = { $0 == 1 ? 6 : 0 }
      let a = await run(op, s)
      XCTAssertEqual(
        keys(s), ["deletes(57)", "tap(0.60,0.15)", "deletes(28)", "tap(0.60,0.15)", "deletes(10)"], "\(op)")
      emptied(op, a, s, "\(op)")
      XCTAssertEqual(a.retaps, 2, "\(op)")
      XCTAssertEqual(a.clears, 3, "\(op)")
      XCTAssertEqual(s.appFrameReads, 1, "\(op)")
    }
  }

  func testARunThatDoesNotShortenTheFieldEndsTheTaps() async {
    for op in Op.allCases {
      let stuck = FillStandIn("keep-me-zq")
      stuck.afterCaret = 5
      // the tap put the caret before the whole rest: the run after it takes nothing
      stuck.tapLeaves = { _ in 5 }
      let a = await run(op, stuck)
      XCTAssertEqual(keys(stuck), ["deletes(14)", "tap(0.60,0.15)", "deletes(9)"], "\(op)")
      XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "me-zq"), "\(op)")
      XCTAssertEqual(a.retaps, 1, "\(op)")
      XCTAssertEqual(stuck.textSends, 0, "\(op)")
      let first = FillStandIn("zq-held", deletesTakeFrom: 99)
      let b = await run(op, first)
      XCTAssertEqual(keys(first), ["deletes(11)", "deletes(11)"], "\(op)")
      XCTAssertEqual(b.kind, .fieldNotEmpty(remains: "zq-held"), "\(op)")
      XCTAssertEqual(b.retaps, 0, "\(op)")
      XCTAssertEqual(first.appFrameReads, 0, "\(op)")
    }
  }

  // a rest before the caret: the first run's keys were partly lost
  func testARestBeforeTheCaretIsTakenByTheRunAfterTheTap() async {
    for op in Op.allCases {
      let s = FillStandIn("zq-held")
      var first = true
      s.deleteTakes = { text, n in
        defer { first = false }
        return String(text.dropLast(first ? 3 : n))
      }
      let a = await run(op, s)
      XCTAssertEqual(keys(s), ["deletes(11)", "tap(0.60,0.15)", "deletes(8)"], "\(op)")
      emptied(op, a, s, "\(op)")
    }
  }

  func testNoTapGoesWhereTheFocusIsNotTheClearedField() async {
    var rows = 0
    for op in Op.allCases {
      for masked in [false, true] {
        let id = masked ? "pin" : "email"
        let elsewhere = [
          FillStandIn.otherRead("me-zq"), .absent,
          FillStandIn("").read("me-zq", identifier: masked ? "email" : "pin", type: masked ? 49 : 50),
        ]
        for read in elsewhere {
          let s = FillStandIn("keep-me-zq")
          s.identifier = id
          s.masked = masked
          s.afterCaret = 5
          s.readOverride = { $0 == 0 ? nil : read }
          let a = await run(op, s, identifier: id)
          let row = "\(op) masked \(masked) \(read.identifier)"
          XCTAssertEqual(keys(s), ["deletes(14)"], row)
          XCTAssertEqual(s.value, "me-zq", row)
          XCTAssertEqual(s.textSends, 0, row)
          XCTAssertEqual(a.retaps, 0, row)
          rows += 1
        }
      }
    }
    XCTAssertEqual(rows, 12)
  }

  func testNoTapGoesWhereTheRunAfterATapMovedTheFocus() async {
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.afterCaret = 5
      s.tapLeaves = { _ in 2 }
      var runs = 0
      s.deleteTakes = { [unowned s] text, n in
        runs += 1
        if runs == 2 { s.other = "zq-other" }
        return String(text.dropLast(n))
      }
      let a = await run(op, s)
      XCTAssertEqual(keys(s), ["deletes(14)", "tap(0.60,0.15)", "deletes(9)"], "\(op)")
      XCTAssertEqual(s.value, "zq", "\(op)")
      XCTAssertEqual(s.other, "zq-other", "\(op)")
      XCTAssertEqual(s.textSends, 0, "\(op)")
      XCTAssertEqual(a.retaps, 1, "\(op)")
      XCTAssertEqual(a.clearResult, .notRead, "\(op)")
    }
  }

  func testARequestThatTappedNoPointGetsTodaysKeys() async {
    var rows = 0
    for op in Op.allCases {
      // no tapped at all, and a tapped that names the field and no point
      for tapped in [false, true] {
        let s = FillStandIn("keep-me-zq")
        s.afterCaret = 5
        let a: FillSequence.Answer
        if tapped {
          let t = FocusInTarget.Tapped(identifier: "email", label: nil)
          a = op == .fill
            ? await FillSequence.fill(.init(text: "ada", tapped: t, focusBound: 6), s.steps)
            : await FillSequence.clear(.init(text: "", tapped: t, focusBound: 6), s.steps)
        } else {
          a = await run(op, s, point: nil)
        }
        let row = "\(op) tapped \(tapped)"
        XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], row)
        XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "me-zq"), row)
        XCTAssertEqual(a.retaps, 0, row)
        XCTAssertEqual(s.appFrameReads, 0, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 4)
  }

  func testNoTapGoesOutsideTheFieldsFrame() async {
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.afterCaret = 5
      let a = await run(op, s, point: Self.aboveField)
      XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], "\(op)")
      XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "me-zq"), "\(op)")
      XCTAssertEqual(a.retaps, 0, "\(op)")
    }
  }

  // a secure field's read gives one mark per character: the lengths decide as in any field
  func testASecureFieldIsTappedAgainByItsLengths() async {
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.identifier = "pin"
      s.masked = true
      s.afterCaret = 5
      let a = await run(op, s, identifier: "pin")
      XCTAssertEqual(keys(s), ["deletes(14)", "tap(0.60,0.15)", "deletes(9)"], "\(op)")
      XCTAssertTrue(a.masked, "\(op)")
      XCTAssertEqual(a.retaps, 1, "\(op)")
      emptied(op, a, s, "\(op)")
    }
  }

  func testRetapAt() {
    let frame: [Double] = [0, 300, 300, 40]
    func at(_ own: [Double]?, last: String? = "zq", same: Bool = true, before: Int = 5, since: Double = 0.5)
      -> [Double]?
    {
      FillSequence.retapAt(
        ownTap: own, last: last, sameField: same, lengthBefore: before, frame: frame, sinceRun: since)
    }
    XCTAssertEqual(at([0.8, 0.5]), [240, 320])
    XCTAssertEqual(at([1, 1]), [300, 340])
    XCTAssertNil(at(nil))
    XCTAssertNil(at([0.8, 0.5], same: false))
    XCTAssertNil(at([0.8, 0.5], last: nil))
    XCTAssertNil(at([0.8, 0.5], last: ""))
    XCTAssertNil(at([0.8, 0.5], before: 2))
    XCTAssertNil(at([0.8, 0.5], since: 0.4))
    XCTAssertNil(at([0.8, -1.5]))
    XCTAssertNil(at([1.01, 0.5]))
  }

  /// The runner sends no forward delete key: on iOS 27 it types U+F728 into the field.
  func testTheRunnerSendsNoForwardDeleteKey() throws {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
      .deletingLastPathComponent()
    var files = 0
    var backward = 0
    for dir in ["SmixRunnerUITests", "Sources/SmixRunnerCore"] {
      let names = try FileManager.default.contentsOfDirectory(atPath: root.appendingPathComponent(dir).path)
      for name in names where name.hasSuffix(".swift") || name.hasSuffix(".m") {
        let text = try String(contentsOf: root.appendingPathComponent(dir).appendingPathComponent(name), encoding: .utf8)
        files += 1
        XCTAssertFalse(text.contains("forwardDelete"), "\(dir)/\(name)")
        XCTAssertFalse(text.contains("\u{F728}"), "\(dir)/\(name)")
        backward += text.components(separatedBy: "XCUIKeyboardKey.delete.rawValue").count - 1
      }
    }
    XCTAssertGreaterThan(files, 50)
    XCTAssertEqual(backward, 2)
  }
}

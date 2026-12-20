import XCTest

@testable import SmixRunnerCore

/// The criterion, read from the cases both runners and the host share.
final class TextLandedTests: XCTestCase {
  private struct Case: Decodable {
    let name: String
    let before: String
    let after: String
    let want: String
    let masked: Bool
    let landed: Bool
  }

  static func fixture(_ name: String) -> URL {
    URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
      .deletingLastPathComponent().deletingLastPathComponent()
      .appendingPathComponent("test-fixtures/text-landed/\(name)")
  }

  // T1
  func testEveryCaseOfTheFixtureIsJudgedAsItSays() throws {
    let data = try Data(contentsOf: Self.fixture("cases.json"))
    let cases = try JSONDecoder().decode([Case].self, from: data)
    XCTAssertEqual(cases.count, 12)
    for c in cases {
      XCTAssertEqual(
        TextLanded.landed(before: c.before, after: c.after, want: c.want, masked: c.masked),
        c.landed, c.name)
    }
  }

  // T2
  func testAPlaceholderIsTriedAgainstTheCriterionFirst() {
    let ph = read("type here", placeholder: "type here")
    XCTAssertEqual(
      run(want: "type here", reads: [ph, ph]), [.lookAgain, .answer(.unread, because: "same_as_placeholder")])
    XCTAssertEqual(TextLanded.held(ph, before: "", want: "abc"), "")
    XCTAssertEqual(
      run(want: "abc", reads: [ph, ph], elapsed: [3.0, 3.1]).last, .answer(.differs, because: nil))
    XCTAssertEqual(TextLanded.held(ph, before: "", want: nil), "")
    let other = read("type here", placeholder: "other")
    XCTAssertEqual(run(want: "type here", reads: [other, other]).last, .answer(.matched, because: nil))
  }

  // T3
  func testDecideAnswersAtTheReadsTheTableNames() {
    var consumed: [Int] = []
    func until(_ want: String, before: String = "", first: TextLanded.Read? = nil,
               _ script: (Int) -> TextLanded.Read) -> TextLanded.Decision {
      var reads: [TextLanded.Read] = []
      for i in 0..<100 {
        reads.append(script(i))
        let d = TextLanded.decide(
          before: before, first: first ?? field(""), reads: reads, want: want,
          elapsed: Double(i) / 10, bound: 3)
        if d != .lookAgain {
          consumed.append(reads.count)
          return d
        }
      }
      return .lookAgain
    }
    // (a) matched at two equal reads, and not at one
    XCTAssertEqual(run(want: "ada", reads: [field("ada")]), [.lookAgain])
    XCTAssertEqual(until("ada") { _ in self.field("ada") }, .answer(.matched, because: nil))
    // (b)
    XCTAssertEqual(until("ada") { _ in self.field("xyz") }, .answer(.differs, because: nil))
    // (c) empty until the bound
    XCTAssertEqual(until("ada") { _ in self.field("") }, .answer(.differs, because: nil))
    // (d) changing at every read
    XCTAssertEqual(
      until("ada") { i in self.field("zz\(i)") }, .answer(.unread, because: "still_changing"))
    // (e)
    XCTAssertEqual(until("ada") { _ in .absent }, .answer(.unread, because: "field_left"))
    // (f)
    XCTAssertEqual(
      until("ada", first: field("", id: "a")) { _ in self.field("ada", id: "b") },
      .answer(.unread, because: "focus_moved"))
    // (g) no identifier, same type and size, origin moved
    XCTAssertEqual(
      until("ada") { _ in self.field("ada", frame: [10, 60, 200, 40]) },
      .answer(.unread, because: "focus_moved"))
    // (h) same frame: same field
    XCTAssertEqual(until("ada") { _ in self.field("ada") }, .answer(.matched, because: nil))
    XCTAssertEqual(TextLanded.same(field(""), field("ada")).1, .typeAndFrame)
    XCTAssertTrue(TextLanded.same(field(""), field("ada")).0)
    // (i)
    XCTAssertEqual(until("ada") { _ in self.field(nil) }, .answer(.unread, because: "no_value"))
    // (j) the text read once and lost is not matched
    let j = ["ada", "adaX", "adaX"]
    XCTAssertEqual(until("ada") { self.field(j[$0]) }, .answer(.differs, because: nil))
    // (k) on its way, then there
    let k = ["a", "ad", "ada", "ada"]
    XCTAssertEqual(until("ada") { self.field(k[$0]) }, .answer(.matched, because: nil))
    // (l) the same short read at every look: differs at the bound, never unread
    XCTAssertEqual(until("ada") { _ in self.field("ad") }, .answer(.differs, because: nil))
    // (m) a read by the look and a read by query of one field are the same field
    let node = StandInNode(label: "Email", type: 49, frame: [10, 50, 200, 40], value: "", focused: true)
    let first = FocusInTarget.look(
      in: node, tapped: .init(identifier: nil, label: "Email"), StandInNode.reader()
    ).read
    let after = TextLanded.Read.of(
      .init(typeNumber: 49, identifier: "", label: "Email", frame: [10, 50, 200, 40],
            value: "ada", placeholder: nil))
    XCTAssertEqual(first.type, "textField")
    XCTAssertEqual(after.type, "textField")
    XCTAssertTrue(TextLanded.same(first, after) == (true, .typeAndFrame))
    XCTAssertEqual(until("ada", first: first) { _ in after }, .answer(.matched, because: nil))
    XCTAssertEqual(consumed.count, 13)
    XCTAssertEqual(consumed, [2, 2, 31, 31, 1, 1, 1, 2, 1, 3, 4, 31, 2])
  }

  /// A field that held other text shows it until the app puts the new value
  /// in: two such reads are text still on its way, not a field that differs.
  func testTheTextFromBeforeIsLookedAtAgainUntilTheBound() {
    for (before, after, secure) in [
      ("old", "oldada", false), ("", "ada", false), ("•••", "••••••", true),
    ] {
      let held = secure ? secureField : { (raw: String) in self.field(raw) }
      let late = Array(repeating: held(before), count: 12) + [held(after), held(after)]
      let judged = decisions(before: before, want: "ada", reads: late)
      XCTAssertEqual(judged.count, 14)
      XCTAssertEqual(judged.dropLast().filter { $0 == .lookAgain }.count, 13, "\(before)")
      XCTAssertEqual(judged.last, .answer(.matched, because: nil), "\(before)")
    }
    // never replaced: it differs, and only at the bound
    let stale = decisions(
      before: "old", want: "ada", reads: Array(repeating: field("old"), count: 31))
    XCTAssertEqual(stale.dropLast().filter { $0 == .lookAgain }.count, 30)
    XCTAssertEqual(stale.last, .answer(.differs, because: nil))
    // the pair: other text that is neither is judged at its second read
    XCTAssertEqual(
      decisions(before: "old", want: "ada", reads: [field("odd"), field("odd")]).last,
      .answer(.differs, because: nil))
  }

  private func secureField(_ raw: String) -> TextLanded.Read {
    .of(.init(typeNumber: 50, identifier: "", label: "", frame: [10, 50, 200, 40], value: raw,
              placeholder: nil))
  }

  /// `decide` after each of `reads`, 0.1 s apart, with a bound of 3 s.
  private func decisions(
    before: String, want: String, reads: [TextLanded.Read]
  ) -> [TextLanded.Decision] {
    (1...reads.count).map { n in
      TextLanded.decide(
        before: before, first: reads[0], reads: Array(reads.prefix(n)), want: want,
        elapsed: Double(n - 1) / 10, bound: 3)
    }
  }

  private func field(
    _ raw: String?, id: String = "", frame: [Double] = [10, 50, 200, 40]
  ) -> TextLanded.Read {
    .of(.init(typeNumber: 49, identifier: id, label: "", frame: frame, value: raw, placeholder: nil))
  }

  private func read(_ raw: String, placeholder: String) -> TextLanded.Read {
    .of(.init(typeNumber: 49, identifier: "f", label: "", frame: [0, 0, 1, 1], value: raw,
              placeholder: placeholder))
  }

  /// `decide` after each of `reads`, the reads made one by one.
  private func run(
    want: String, reads: [TextLanded.Read], elapsed: [Double]? = nil
  ) -> [TextLanded.Decision] {
    (1...reads.count).map { n in
      TextLanded.decide(
        before: "", first: reads[0], reads: Array(reads.prefix(n)), want: want,
        elapsed: elapsed?[n - 1] ?? Double(n - 1) / 10, bound: 3)
    }
  }
}

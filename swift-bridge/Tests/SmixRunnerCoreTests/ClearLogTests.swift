import XCTest

@testable import SmixRunnerCore

/// What a read of the clear's poll is called, and the lines the log holds.
final class ClearLogTests: XCTestCase {
  private let root = StandInNode([
    StandInNode(id: "email", type: 49, value: nil, focused: true)
  ])

  // E12
  func testAValueThatIsNoStringIsToldFromNoValue() {
    func kind(_ value: String?, _ notString: Bool) -> TextLanded.ValueKind {
      TextLanded.Read.of(
        .init(typeNumber: 49, identifier: "", label: "", frame: [], value: value, placeholder: nil,
              valueNotString: notString)
      ).valueKind
    }
    XCTAssertEqual([kind("a", false), kind(nil, false), kind(nil, true)], [.string, .missing, .notString])
    var reader = StandInNode.reader()
    let tapped = FocusInTarget.Tapped(identifier: "email", label: nil)
    XCTAssertEqual(FocusInTarget.look(in: root, tapped: tapped, reader).read.valueKind, .missing)
    reader.valueNotString = { _ in true }
    XCTAssertEqual(FocusInTarget.look(in: root, tapped: tapped, reader).read.valueKind, .notString)
  }

  // E12
  func testTheLinesOfAClear() {
    var a = FillSequence.Answer(.init(text: "zq-marker"))
    a.beforeText = "zq-marker"
    a.clears = 2
    a.firstForm = .text
    a.clearResult = .notRead
    a.clearReads = [
      .init(present: true, type: "textField", same: true, valueKind: .text, ms: 500, decision: .clearAgain(deletes: 13)),
      .init(present: true, type: "textField", same: true, valueKind: .missing, ms: 610, decision: .lookAgain),
      .init(present: true, type: "textField", same: false, valueKind: .notAString, ms: 720, decision: .lookAgain),
      .init(present: false, type: "", same: false, valueKind: .missing, ms: 2010, decision: .residue),
    ]
    let lines = FillSequence.logLines(a, route: .clear, request: 7)
    XCTAssertEqual(lines, [
      "smix-runner: fill-clear-read req=7 n=1 ms=500 present=true type=textField same=true value=text decision=clearAgain",
      "smix-runner: fill-clear-read req=7 n=2 ms=610 present=true type=textField same=true value=missing decision=lookAgain",
      "smix-runner: fill-clear-read req=7 n=3 ms=720 present=true type=textField same=false value=not-a-string decision=lookAgain",
      "smix-runner: fill-clear-read req=7 n=4 ms=2010 present=false type=- same=false value=missing decision=residue",
      "smix-runner: fill-clear-end req=7 route=clear reads=4 clears=2 first=text result=not-read forward=false",
    ])
    XCTAssertFalse(lines.joined().contains("zq-marker"))
    a.clears = nil
    XCTAssertEqual(FillSequence.logLines(a, route: .clear, request: 8), [])
  }

  // E12
  func testEveryReadOfThePollHasItsLine() async {
    let s = FillStandIn("zq-held", deletesTakeFrom: 1)
    s.emptyForm = .missing
    s.readOverride = { $0 == 1 ? s.read("zq") : nil }
    let a = await FillSequence.fill(.init(text: "ada"), s.steps)
    let lines = FillSequence.logLines(a, route: .fill, request: 1)
    XCTAssertEqual(lines.filter { $0.contains("fill-clear-read") }.count, 3)
    XCTAssertEqual(a.clearReads.map(\.ms), [0, 100, 200])
    XCTAssertEqual(lines.last, "smix-runner: fill-clear-end req=1 route=fill reads=3 clears=1 first=text result=empty-pair forward=false")
  }

  private func end(_ held: String, _ set: (FillStandIn) -> Void = { _ in }) async -> String {
    let s = FillStandIn(held)
    set(s)
    let a = await FillSequence.fill(.init(text: "ada"), s.steps)
    let line = FillSequence.logLines(a, route: .fill, request: 1).last ?? ""
    return line.components(separatedBy: "clears=").last ?? ""
  }

  // E12: the first read's form and how the clear ended, whatever the fill answered
  func testTheEndLineNamesTheFirstReadAndTheClearsOwnResult() async {
    let failedText = FillStandIn("zq-held")
    failedText.emptyForm = .missing
    failedText.textFails = true
    let failed = await FillSequence.fill(.init(text: "ada"), failedText.steps)
    XCTAssertEqual(failed.kind, .sendFailed)

    let ends = [
      await end("zq") { $0.emptyForm = .missing; $0.textFails = true },
      await end("zq"),
      await end("") { $0.textFails = true },
      await end("") { $0.emptyForm = .missing },
      await end("") { $0.readOverride = { $0 == 0 ? .absent : nil } },
      await end("") { $0.emptyForm = .placeholder("type here"); $0.deletesFail = true },
      await end("") { $0.emptyForm = .placeholder("type here") },
      await end("zq") { $0.deletesTakeFrom = 99 },
      await end("zq") { s in s.readOverride = { $0 == 0 ? nil : .absent } },
    ]
    XCTAssertEqual(ends, [
      "1 first=text result=empty-pair forward=false",
      "1 first=text result=empty-string forward=false",
      "0 first=empty result=empty-string forward=false",
      "1 first=no-string result=blind forward=false",
      "1 first=absent result=blind forward=false",
      "0 first=text result=sendFailed forward=false",
      "1 first=text result=empty-placeholder forward=false",
      "2 first=text result=residue forward=false",
      "1 first=text result=not-read forward=false",
    ])
  }
}

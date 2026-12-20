import XCTest

@testable import SmixRunnerCore

/// A clear taps again only where nothing is drawn over the field: a field
/// low on a screen that does not scroll can sit under the keyboard, and the
/// tap would press a key there.
final class FillRetapCoverTests: XCTestCase {
  private enum Op: CaseIterable { case fill, clear }

  /// app frame [0, 0, 400, 800]; the keyboard's window spans it, its keys
  /// from y=610 and the bar above them from y=566
  private static let keyboardWindow = FillSequence.RetapLook.Window(
    frame: [0, 0, 400, 800], holdsFocus: false, keyboard: [0, 610, 400, 190],
    frames: [[0, 0, 400, 800], [0, 566, 400, 234], [0, 610, 400, 190], [10, 620, 30, 40]])

  /// the keyboard's window reported as the bar and the keys alone: its frame
  /// and their container are one, so no frame inside it reaches above the keys
  private static let barAndKeysWindow = FillSequence.RetapLook.Window(
    frame: [0, 566, 400, 234], holdsFocus: false, keyboard: [0, 610, 400, 190],
    frames: [[0, 566, 400, 234], [0, 566, 400, 234], [0, 610, 400, 190], [10, 620, 30, 40]])

  /// the keyboard hanging in the window that holds the focused field
  private static let focusedKeyboardWindow = FillSequence.RetapLook.Window(
    frame: [0, 0, 400, 800], holdsFocus: true, keyboard: [0, 610, 400, 190],
    frames: [[0, 0, 400, 800], [0, 566, 400, 234], [0, 610, 400, 190], [10, 620, 30, 40]])

  private static let keyboardShapes: [(String, FillSequence.RetapLook.Window)] = [
    ("spanning", keyboardWindow), ("bar and keys", barAndKeysWindow), ("focused", focusedKeyboardWindow),
  ]

  private func run(_ op: Op, _ s: FillStandIn, point: [Double]) async -> FillSequence.Answer {
    let tapped = FocusInTarget.Tapped(identifier: "email", label: nil, point: point)
    switch op {
    case .fill: return await FillSequence.fill(.init(text: "ada", tapped: tapped, focusBound: 6), s.steps)
    case .clear: return await FillSequence.clear(.init(text: "", tapped: tapped, focusBound: 6), s.steps)
    }
  }

  private func keys(_ s: FillStandIn) -> [String] {
    s.log.filter { $0.hasPrefix("deletes") || $0.hasPrefix("tap") }
  }

  private func decisions(_ op: Op, _ a: FillSequence.Answer) -> [String] {
    FillSequence.logLines(a, route: op == .fill ? .fill : .clear, request: 1)
      .compactMap { $0.components(separatedBy: "decision=").dropFirst().first }
  }

  /// field frames whose place (0.8, 0.5) lies under the keys, under the bar
  /// above them, with each shape of the keyboard's window, and under an
  /// alert's window
  private static let coveredRows: [(String, [Double], [FillSequence.RetapLook.Window])] =
    keyboardShapes.flatMap { shape, w in
      [("keys \(shape)", [0, 600, 300, 40], [w]), ("bar \(shape)", [0, 560, 300, 40], [w])]
    } + [("alert", [0, 100, 300, 40], [.init(frame: [200, 80, 150, 100], holdsFocus: false)])]

  func testNoTapGoesWhereTheKeyboardOrAnotherWindowCoversThePlace() async {
    var rows = 0
    for op in Op.allCases {
      for (name, frame, windows) in Self.coveredRows {
        let s = FillStandIn("keep-me-zq")
        s.afterCaret = 5
        s.frame = frame
        s.windows = windows
        let a = await run(op, s, point: [0.6, (frame[1] + 20) / 800])
        let row = "\(op) \(name)"
        XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], row)
        XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "me-zq"), row)
        XCTAssertEqual(a.clearResult, .residue, row)
        XCTAssertEqual(a.retaps, 0, row)
        XCTAssertEqual(s.textSends, 0, row)
        XCTAssertEqual(s.retapLooks, 1, row)
        XCTAssertEqual(decisions(op, a).filter { $0 == "covered" }.count, 1, row)
        XCTAssertFalse(decisions(op, a).contains("tapAgain"), row)
        XCTAssertTrue(
          FillSequence.logLines(a, route: .fill, request: 1).last?.hasSuffix("result=residue retaps=0") == true, row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 14)
  }

  func testATapGoesWhereTheKeyboardLeavesThePlaceFree() async {
    var rows = 0
    for op in Op.allCases {
      // above the bar, and just above it, with each shape of the keyboard's window
      for (shape, w) in Self.keyboardShapes {
        for frame: [Double] in [[0, 100, 300, 40], [0, 520, 300, 40]] {
          let s = FillStandIn("keep-me-zq")
          s.afterCaret = 5
          s.frame = frame
          s.windows = [w]
          let a = await run(op, s, point: [0.6, (frame[1] + 20) / 800])
          let row = "\(op) \(shape) \(frame)"
          XCTAssertEqual(
            keys(s), ["deletes(14)", "tap(0.60,\(String(format: "%.2f", (frame[1] + 20) / 800)))", "deletes(9)"], row)
          XCTAssertEqual(a.kind, op == .fill ? .matched : .cleared, row)
          XCTAssertEqual(s.value, op == .fill ? "ada" : "", row)
          XCTAssertEqual(a.retaps, 1, row)
          XCTAssertEqual(s.retapLooks, 1, row)
          XCTAssertFalse(decisions(op, a).contains("covered"), row)
          rows += 1
        }
      }
    }
    XCTAssertEqual(rows, 12)
  }

  func testWhatAWindowCovers() {
    let look = FillSequence.RetapLook(
      field: [0, 100, 300, 40], app: [0, 0, 400, 800],
      windows: [
        .init(frame: [0, 0, 400, 800], holdsFocus: true), Self.keyboardWindow,
        .init(frame: [200, 80, 150, 100], holdsFocus: false),
      ])
    XCTAssertEqual(look.covers, [[0, 566, 400, 234], [200, 80, 150, 100]])
    XCTAssertTrue(look.covered([5, 566]))
    XCTAssertTrue(look.covered([399, 799]))
    XCTAssertFalse(look.covered([5, 565]))
    XCTAssertTrue(look.covered([200, 120]))
    XCTAssertFalse(look.covered([199, 120]))
    let app: [Double] = [0, 0, 400, 800]
    XCTAssertEqual(Self.barAndKeysWindow.covers(app: app), [[0, 610, 400, 190], [0, 566, 400, 234]])
    XCTAssertEqual(Self.focusedKeyboardWindow.covers(app: app), [[0, 566, 400, 234]])
    XCTAssertEqual(FillSequence.RetapLook.Window(frame: app, holdsFocus: true).covers(app: app), [])
  }
}

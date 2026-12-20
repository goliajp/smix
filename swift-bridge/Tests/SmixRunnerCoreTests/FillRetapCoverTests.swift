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
      .compactMap { $0.components(separatedBy: "decision=").dropFirst().first?.components(separatedBy: " ").first }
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
        let a = await run(op, s, point: [0.6, (frame[1] + 20.0) / 800.0])
        let row = "\(op) \(name)"
        XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], row)
        XCTAssertEqual(a.kind, .fieldNotEmpty(remains: "me-zq"), row)
        XCTAssertEqual(a.clearResult, .residue, row)
        XCTAssertEqual(a.retaps, 0, row)
        XCTAssertEqual(s.textSends, 0, row)
        XCTAssertEqual(s.retapLooks, 1, row)
        XCTAssertEqual(decisions(op, a).filter { $0 == "covered" }.count, 1, row)
        XCTAssertFalse(decisions(op, a).contains("tapAgain"), row)
        let point = String(format: "%.1f", frame[1] + 20)
        XCTAssertEqual(
          FillSequence.logLines(a, route: .fill, request: 1).filter {
            $0.contains("decision=covered cover=[") && $0.hasSuffix(",\(point)]")
          }.count, 1, row)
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
          let a = await run(op, s, point: [0.6, (frame[1] + 20.0) / 800.0])
          let row = "\(op) \(shape) \(frame)"
          XCTAssertEqual(
            keys(s), ["deletes(14)", "tap(0.60,\(String(format: "%.2f", (frame[1] + 20) / 800)))", "deletes(9)"], row)
          XCTAssertEqual(a.kind, op == .fill ? .matched : .cleared, row)
          XCTAssertEqual(s.value, op == .fill ? "ada" : "", row)
          XCTAssertEqual(a.retaps, 1, row)
          XCTAssertEqual(s.retapLooks, 1, row)
          XCTAssertFalse(decisions(op, a).contains("covered"), row)
          XCTAssertEqual(
            FillSequence.logLines(a, route: .fill, request: 1).filter {
              $0.contains("decision=tapAgain cover=none point=[")
            }.count, 1, row)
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
    XCTAssertEqual(Self.barAndKeysWindow.covers(app: app), [[0, 566, 400, 234], [0, 566, 400, 234]])
    XCTAssertEqual(Self.focusedKeyboardWindow.covers(app: app), [[0, 566, 400, 234]])
    XCTAssertEqual(FillSequence.RetapLook.Window(frame: app, holdsFocus: true).covers(app: app), [])
  }

  /// Frames read on an iOS 27 simulator (402x874) with the keyboard up: the
  /// app's window, a window holding only the input view's host and the
  /// keyboard's own window all span the screen; the keys run from y=590 and
  /// the bar's container from 573 over a text field (nf_other, long_area),
  /// from 546 over a password field and from 505 over a web page's field.
  private static let deviceApp: [Double] = [0, 0, 402, 874]
  private static let inputHostWindow = FillSequence.RetapLook.Window(frame: deviceApp, holdsFocus: false)
  private static func deviceKeyboardWindow(barTop: Double, holdsFocus: Bool = false)
    -> FillSequence.RetapLook.Window
  {
    .init(
      frame: deviceApp, holdsFocus: holdsFocus, keyboard: [0, 590, 402, 226],
      frames: [
        deviceApp, deviceApp, [0, barTop, 402, 874 - barTop], [0, 590, 402, 226], [0, 590, 402, 284],
        [8.5, 805.7, 68.1, 68.7], [325.4, 805.4, 68.1, 68.7],
      ])
  }
  /// (row, field frame, top of the bar's container)
  private static let deviceFields: [(String, [Double], Double)] = [
    ("nf_other", [16, 323.3, 370, 36], 573), ("long_area", [20, 82, 320, 121], 573),
    ("live-password", [16, 348.7, 370, 44], 546), ("web_area", [20, 149.1, 362, 36], 505),
  ]

  func testOnTheDeviceGeometryOnlyTheKeysAndTheBarCover() {
    var rows = 0
    for (name, field, barTop) in Self.deviceFields {
      let kbWindow = Self.deviceKeyboardWindow(barTop: barTop)
      // the keyboard in its own window, and hanging in the focused one under
      // a content container from below the navigation bar to the bottom
      let shapes: [(String, [FillSequence.RetapLook.Window])] = [
        ("own window", [.init(frame: Self.deviceApp, holdsFocus: true), Self.inputHostWindow, kbWindow]),
        (
          "focused window",
          [
            {
              var w = Self.deviceKeyboardWindow(barTop: barTop, holdsFocus: true)
              w.frames.append([0, 62, 402, 812])
              return w
            }(), Self.inputHostWindow,
          ]
        ),
      ]
      for (shape, windows) in shapes {
        let look = FillSequence.RetapLook(field: field, app: Self.deviceApp, windows: windows)
        let row = "\(name) \(shape)"
        let x = field[0] + field[2] * 0.8
        XCTAssertNil(look.cover(holding: [x, field[1] + field[3] / 2]), row)
        XCTAssertEqual(look.cover(holding: [x, 700]), [0, barTop, 402, 874 - barTop], row)
        XCTAssertEqual(look.cover(holding: [x, (barTop + 590) / 2]), [0, barTop, 402, 874 - barTop], row)
        XCTAssertNil(look.cover(holding: [x, barTop - 1]), row)
        rows += 1
      }
    }
    XCTAssertEqual(rows, 8)
  }

  func testOnTheDeviceGeometryATapGoesToAFieldAtTheTop() async {
    var rows = 0
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.afterCaret = 5
      s.appFrame = Self.deviceApp
      s.frame = [16, 323.3, 370, 36]
      s.windows = [Self.inputHostWindow, Self.deviceKeyboardWindow(barTop: 573)]
      let a = await run(op, s, point: [0.6, 341.3 / 874.0])
      XCTAssertEqual(keys(s), ["deletes(14)", "tap(0.60,0.39)", "deletes(9)"], "\(op)")
      XCTAssertEqual(a.retaps, 1, "\(op)")
      XCTAssertEqual(
        FillSequence.logLines(a, route: .fill, request: 1).filter {
          $0.hasSuffix("decision=tapAgain cover=none point=[241.2,341.3]")
        }.count, 1, "\(op)")
      rows += 1
    }
    XCTAssertEqual(rows, 2)
  }

  /// The keyboard's own window as read with the field mv_below lying behind
  /// the keyboard: the bar's containers from 573 hold that field whole, the
  /// keys run from 590 to 816 and the row with the Emoji and dictation keys
  /// sits in their container down to 874.
  private static let keyboardBehindField: [Double] = [20, 577, 362, 36]
  private static let deviceKeyboardOwnWindow = FillSequence.RetapLook.Window(
    frame: deviceApp, holdsFocus: false, keyboard: [0, 590, 402, 226],
    frames: [
      deviceApp, deviceApp, [0, 573, 402, 301], [0, 573, 402, 302], [0, 573, 402, 302], [0, 573, 402, 302],
      [0, 590, 402, 226], [0, 590, 402, 226], [0, 590, 402, 284],
      [8.477, 805.699, 68.085, 68.735], [8.477, 805.699, 0, 0],
      [325.437, 805.366, 68.085, 68.735], [325.437, 805.366, 0, 0],
    ])
  private static let deviceInputHostWindow = FillSequence.RetapLook.Window(
    frame: deviceApp, holdsFocus: false, keyboard: nil,
    frames: [deviceApp, deviceApp, deviceApp, [0, 573, 402, 301], [0, 573, 402, 301]])

  func testOnTheDeviceGeometryTheBarOverAFieldBehindTheKeysAndTheKeysUnderThemCover() {
    let look = FillSequence.RetapLook(
      field: Self.keyboardBehindField, app: Self.deviceApp,
      windows: [
        .init(frame: Self.deviceApp, holdsFocus: true), Self.deviceInputHostWindow, Self.deviceKeyboardOwnWindow,
      ])
    XCTAssertEqual(look.covers, [[0, 573, 402, 302]])
    let points: [(String, [Double])] = [
      ("mv_below in the bar", [20.0 + 362.0 * 0.2, 584.0]), ("Emoji key", [8.477 + 34.0, 805.699 + 34.0]),
      ("dictation key", [325.437 + 34.0, 805.366 + 34.0]), ("below the keys", [200.0, 830.0]),
    ]
    for (row, point) in points {
      XCTAssertEqual(look.cover(holding: point), [0, 573, 402, 302], row)
    }
    XCTAssertEqual(points.count, 4)
    XCTAssertNil(look.cover(holding: [100, 572]))
  }

  func testOnTheDeviceGeometryATapGoesNotIntoTheBarOverAFieldBehindTheKeys() async {
    var rows = 0
    for op in Op.allCases {
      let s = FillStandIn("keep-me-zq")
      s.afterCaret = 5
      s.appFrame = Self.deviceApp
      s.frame = Self.keyboardBehindField
      s.windows = [Self.deviceInputHostWindow, Self.deviceKeyboardOwnWindow]
      let a = await run(op, s, point: [0.2, 584.0 / 874.0])
      XCTAssertEqual(keys(s), ["deletes(14)", "deletes(9)"], "\(op)")
      XCTAssertEqual(a.retaps, 0, "\(op)")
      XCTAssertEqual(
        FillSequence.logLines(a, route: .fill, request: 1).filter {
          $0.contains("decision=covered cover=[0.0,573.0,402.0,302.0]")
        }.count, 1, "\(op)")
      rows += 1
    }
    XCTAssertEqual(rows, 2)
  }
}

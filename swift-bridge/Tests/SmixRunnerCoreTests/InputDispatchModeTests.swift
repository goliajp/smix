// `Input-Dispatch-Mode` decides how /fill sends the characters.
//
// The header has been in the wire format since v1 and the client has
// always sent it; no runner read it, so `smix run --force-key-events`
// changed nothing. Then a runner read it and took any value it did not
// know as a third mode that behaved as the default: a caller who spelt
// `key-events` another way got the default with no word said.

import FlyingFox
import XCTest

@testable import SmixRunnerCore

final class InputDispatchModeTests: XCTestCase {

  func testAbsentHeaderMeansAccessibilityResolution() {
    // Every existing flow sends no header and keeps the default.
    XCTAssertEqual(SmixRunnerServer.InputDispatchMode.parse(nil), .a11y)
    XCTAssertEqual(SmixRunnerServer.InputDispatchMode.parse(""), .a11y)
  }

  func testTheTwoModesAreSpelledAsTheWireFormatSpellsThem() {
    XCTAssertEqual(SmixRunnerServer.InputDispatchMode.parse("key-events"), .keyEvents)
    XCTAssertEqual(SmixRunnerServer.InputDispatchMode.parse("a11y"), .a11y)
    XCTAssertEqual(SmixRunnerServer.InputDispatchMode.allCases.count, 2)
  }

  func testAValueThisRunnerDoesNotKnowIsNoMode() {
    let unknown = ["auto", "keyevents", "key_events", "A11Y"]
    for raw in unknown {
      XCTAssertNil(SmixRunnerServer.InputDispatchMode.parse(raw), raw)
    }
    XCTAssertEqual(unknown.count, 4)
  }

  func testAnUnknownModeIsAnsweredFourHundredNamingTheModesAndNothingIsTyped() async throws {
    let port = try await RouteHarness.freePort()
    let fills = FillCount()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        fillHandler: { _, _, _, dispatch, _, _ in
          await fills.add(dispatch)
          return .success(focusMs: 0, daemonSendMs: 0)
        }
      )
    }
    defer { runTask.cancel() }
    try await RouteHarness.waitUp(port)

    let (status, body) = try await fill(port, mode: "auto")
    XCTAssertEqual(status, 400, body)
    for named in ["`auto`", "`a11y`", "`key-events`"] {
      XCTAssertTrue(body.contains(named), "\(named) not in \(body)")
    }
    let afterUnknown = await fills.modes
    XCTAssertEqual(afterUnknown.count, 0, "an unknown mode reached the fill handler")

    let (known, knownBody) = try await fill(port, mode: "key-events")
    XCTAssertEqual(known, 200, knownBody)
    let afterKnown = await fills.modes
    XCTAssertEqual(afterKnown, [.keyEvents])

    await RouteHarness.shutdown(port, runTask)
  }

  private func fill(_ port: UInt16, mode: String) async throws -> (Int, String) {
    var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/fill")!)
    req.httpMethod = "POST"
    req.httpBody = Data(#"{"selector":{"text":"_focused_"},"text":"hi"}"#.utf8)
    req.setValue("application/json", forHTTPHeaderField: "Content-Type")
    req.setValue(mode, forHTTPHeaderField: "Input-Dispatch-Mode")
    let (data, resp) = try await URLSession.shared.data(for: req)
    return ((resp as? HTTPURLResponse)?.statusCode ?? 0, String(decoding: data, as: UTF8.self))
  }

  actor FillCount {
    private(set) var modes: [SmixRunnerServer.InputDispatchMode] = []
    func add(_ m: SmixRunnerServer.InputDispatchMode) { modes.append(m) }
  }
}

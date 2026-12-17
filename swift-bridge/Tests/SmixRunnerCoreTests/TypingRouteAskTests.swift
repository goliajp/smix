import FlyingFox
import XCTest

@testable import SmixRunnerCore

// What `/fill`, `/clear` and `/input-text` hand their handler: the request's
// `Input-Dispatch-Mode` as `keyEvents`, and a `tapped` that names a place only.
final class TypingRouteAskTests: XCTestCase {
  private static let routes = ["fill", "clear", "input-text"]

  actor Asks {
    private(set) var seen: [String: [FillSequence.Ask]] = [:]
    func add(_ route: String, _ ask: FillSequence.Ask) { seen[route, default: []].append(ask) }
  }

  private func serve(_ asks: Asks) async throws -> (UInt16, Task<Void, Error>) {
    let port = try await RouteHarness.freePort()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port, tapHandler: { _, _ in .notFound }, snapshotHandler: { _ in nil },
        fillHandler: { req, _, _ in
          await asks.add("fill", req.ask)
          return .notFound
        },
        clearHandler: { req, _ in
          await asks.add("clear", req.ask)
          return .notFound
        },
        inputTextHandler: { req in
          await asks.add("input-text", req.ask)
          return FillSequence.Answer(req.ask)
        })
    }
    try await RouteHarness.waitUp(port)
    return (port, runTask)
  }

  private func post(_ port: UInt16, _ route: String, _ extra: String, mode: String? = nil)
    async throws -> (Int, [String: Any]?)
  {
    let head = route == "input-text" ? #"{"text":"a""# : #"{"selector":{"text":"_focused_"},"text":"a""#
    var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/\(route)")!)
    req.httpMethod = "POST"
    req.httpBody = Data((head + extra + "}").utf8)
    if let mode { req.setValue(mode, forHTTPHeaderField: "Input-Dispatch-Mode") }
    let (data, resp) = try await URLSession.shared.data(for: req)
    let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    return ((resp as? HTTPURLResponse)?.statusCode ?? 0, json)
  }

  func testTheHeaderReachesTheAskOnEveryTypingRoute() async throws {
    let asks = Asks()
    let (port, runTask) = try await serve(asks)
    defer { runTask.cancel() }
    for route in Self.routes {
      _ = try await post(port, route, "")
      _ = try await post(port, route, "", mode: "key-events")
      _ = try await post(port, route, "", mode: "a11y")
      let (status, body) = try await post(port, route, "", mode: "keyevents")
      XCTAssertEqual(status, 400, route)
      XCTAssertTrue((body?["reason"] as? String)?.contains("`key-events`") == true, route)
    }
    let seen = await asks.seen
    for route in Self.routes {
      XCTAssertEqual(seen[route]?.map(\.keyEvents), [false, true, false], route)
    }
    XCTAssertEqual(seen.count, 3)
    await RouteHarness.shutdown(port, runTask)
  }

  func testATappedPlaceAloneReachesTheHandlerAndATappedOfNothingDoesNot() async throws {
    let asks = Asks()
    let (port, runTask) = try await serve(asks)
    defer { runTask.cancel() }
    let refusals = [
      (#","tapped":{},"focusBoundMs":6000"#, "tapped names no identifier, no label and no point"),
      (#","tapped":{"point":[0.5,1.5]},"focusBoundMs":6000"#, "tapped.point not two numbers from 0 to 1"),
      (#","tapped":{"point":[0.5]},"focusBoundMs":6000"#, "tapped.point not two numbers from 0 to 1"),
      (#","tapped":{"point":["0.5",0.5]},"focusBoundMs":6000"#, "tapped.point not two numbers from 0 to 1"),
    ]
    for route in Self.routes {
      _ = try await post(port, route, #","tapped":{"point":[0.25,0.75]},"focusBoundMs":6000"#)
      for (extra, reason) in refusals {
        let (status, body) = try await post(port, route, extra)
        XCTAssertEqual(status, 400, "\(route) \(extra)")
        XCTAssertEqual(body?["reason"] as? String, reason, "\(route) \(extra)")
      }
    }
    let seen = await asks.seen
    for route in Self.routes {
      XCTAssertEqual(seen[route]?.count, 1, route)
      XCTAssertEqual(
        seen[route]?.first?.tapped, FocusInTarget.Tapped(identifier: nil, label: nil, point: [0.25, 0.75]), route)
      XCTAssertEqual(seen[route]?.first?.focusBound, 6, route)
    }
    await RouteHarness.shutdown(port, runTask)
  }

  // a named field that matched and could not be read is refused before any
  // key in its own words, not as a field that is not on screen
  func testAFieldNotReadIsItsOwnRefusalOnFillAndClear() async throws {
    let port = try await RouteHarness.freePort()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port, tapHandler: { _, _ in .notFound }, snapshotHandler: { _ in nil },
        fillHandler: { _, _, _ in .fieldNotRead(saw: "zq-saw") },
        clearHandler: { _, _ in .fieldNotRead(saw: "zq-saw") })
    }
    try await RouteHarness.waitUp(port)
    defer { runTask.cancel() }
    let routes = ["fill", "clear"]
    for route in routes {
      let (status, body) = try await post(port, route, "")
      XCTAssertEqual(status, 200, route)
      XCTAssertEqual(body?["ok"] as? Bool, false, route)
      XCTAssertEqual(body?["error"] as? String, "field_not_read", route)
      XCTAssertEqual(body?["saw"] as? String, "zq-saw", route)
      XCTAssertEqual((body?["selector"] as? [String: Any])?["text"] as? String, "_focused_", route)
    }
    XCTAssertEqual(routes.count, 2)
    await RouteHarness.shutdown(port, runTask)
  }
}

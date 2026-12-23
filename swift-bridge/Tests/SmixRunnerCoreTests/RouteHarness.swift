import FlyingFox
import XCTest

@testable import SmixRunnerCore

/// A real runner server on a free port, for tests that drive a route.
enum RouteHarness {
  static func freePort() async throws -> UInt16 {
    let probe = SmixRunnerServer.makeServer(port: 0)
    let probeTask = Task { _ = try? await probe.run() }
    var port: UInt16 = 0
    for _ in 0..<100 {
      if let a = await probe.listeningAddress {
        switch a {
        case .ip4(_, let p), .ip6(_, let p): port = p
        case .unix: break
        }
        if port != 0 { break }
      }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    await probe.stop(timeout: 0.5)
    probeTask.cancel()
    XCTAssertNotEqual(port, 0, "probe server did not bind")
    return port
  }

  static func waitUp(_ port: UInt16) async throws {
    var up = false
    for _ in 0..<100 {
      if let (_, resp) = try? await URLSession.shared.data(
        from: URL(string: "http://127.0.0.1:\(port)/health")!),
        (resp as? HTTPURLResponse)?.statusCode == 200
      {
        up = true
        break
      }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertTrue(up, "server did not come up on :\(port)")
  }

  static func shutdown(_ port: UInt16, _ task: Task<Void, Error>) async {
    var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/shutdown")!)
    req.httpMethod = "POST"
    _ = try? await URLSession.shared.data(for: req)
    _ = try? await task.value
  }
}

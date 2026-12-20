import XCTest

@testable import SmixRunnerCore

/// `lookBoundMs` on `/tap-by-id` and `/tap`, from the request to the handler.
final class LookBoundRouteTests: XCTestCase {
  func test_aWholeNumberOfMillisecondsIsTaken() throws {
    func byId(_ field: String) throws -> Int? {
      try TapByIdRoute.decode(Data(#"{"id":"x"\#(field)}"#.utf8)).lookBoundMs
    }
    func tap(_ field: String) throws -> Int? {
      try TapRoute.decode(Data(#"{"selector":{"text":"x"}\#(field)}"#.utf8)).lookBoundMs
    }
    for decode in [byId, tap] {
      XCTAssertNil(try decode(""))
      XCTAssertEqual(try decode(#","lookBoundMs":0"#), 0)
      XCTAssertEqual(try decode(#","lookBoundMs":700"#), 700)
      XCTAssertEqual(try decode(#","lookBoundMs":2147483647"#), 2_147_483_647)
    }
  }

  func test_theHandlerGetsTheBoundAndTheAnswerIsItsOwn() async throws {
    let bounds = Bounds()
    try await serving(bounds) { port in
      for (field, want) in [("", Int?.none), (#","lookBoundMs":0"#, 0), (#","lookBoundMs":700"#, 700)] {
        let (status, body) = try await self.post(port, "/tap-by-id", #"{"id":"x"\#(field)}"#)
        XCTAssertEqual(status, 200)
        XCTAssertEqual(
          body,
          #"{"ok":false,"lookedMs":41,"scroll":{"rounds":8,"swipes":9,"ms":6200},"settleMs":300}"#)
        let byId = await bounds.byId.last
        XCTAssertEqual(byId, .some(want))

        _ = try await self.post(port, "/tap", #"{"selector":{"text":"x"}\#(field)}"#)
        let tap = await bounds.tap.last
        XCTAssertEqual(tap, .some(want))
      }
    }
  }

  func test_whatIsNotAWholeNumberIsRefusedAndReachesNoHandler() async throws {
    let bounds = Bounds()
    try await serving(bounds) { port in
      for bad in ["-1", "true", "0.5", #""700""#, "1e300", "null", "2147483648"] {
        for (path, named) in [("/tap-by-id", #""id":"x""#), ("/tap", #""selector":{"text":"x"}"#)] {
          let (status, body) = try await self.post(port, path, #"{\#(named),"lookBoundMs":\#(bad)}"#)
          XCTAssertEqual(status, 400, "\(path) \(bad)")
          XCTAssertTrue(body.contains("lookBoundMs not a whole number"), "\(path) \(bad): \(body)")
        }
      }
    }
    let (byId, tap) = (await bounds.byId.count, await bounds.tap.count)
    XCTAssertEqual([byId, tap], [0, 0])
  }

  func test_hittableAnswersAsWithoutTheBoundWhateverItSays() async throws {
    try await serving(Bounds()) { port in
      let (status, plain) = try await self.post(port, "/hittable", #"{"id":"x"}"#)
      XCTAssertEqual(status, 200)
      for field in ["700", "-1", "true", "0.5", #""700""#] {
        let (s, body) = try await self.post(port, "/hittable", #"{"id":"x","lookBoundMs":\#(field)}"#)
        XCTAssertEqual(s, 200, field)
        XCTAssertEqual(body, plain, field)
      }
    }
  }

  func test_theRequestNamesTheLookMethod() async throws {
    let bounds = Bounds()
    try await serving(bounds) { port in
      for asked in ["again", "wait", nil] {
        _ = try await self.post(port, "/tap-by-id", #"{"id":"x"}"#, lookMethod: asked)
        _ = try await self.post(port, "/tap", #"{"selector":{"text":"x"}}"#, lookMethod: asked)
      }
    }
    let seen = await bounds.methods
    XCTAssertEqual(seen, [.again, .again, .wait, .wait, .unlessAsked, .unlessAsked])
  }

  actor Bounds {
    private(set) var byId: [Int?] = []
    private(set) var tap: [Int?] = []
    private(set) var methods: [TargetLook.Method] = []
    func byId(_ bound: Int?, _ method: TargetLook.Method) {
      byId.append(bound)
      methods.append(method)
    }
    func tap(_ bound: Int?, _ method: TargetLook.Method) {
      tap.append(bound)
      methods.append(method)
    }
  }

  private func serving(_ bounds: Bounds, _ body: (UInt16) async throws -> Void) async throws {
    let port = try await RouteHarness.freePort()
    let task = Task {
      try await SmixRunnerServer().runForever(
        port: port,
        tapHandler: { request, _ in
          await bounds.tap(request.lookBoundMs, SmixRunnerServer.currentContext.lookMethod)
          return .notFound
        },
        snapshotHandler: { _ in nil },
        hittableHandler: { _ in .found(hittable: true) },
        tapByIdHandler: { _, bound in
          await bounds.byId(bound, SmixRunnerServer.currentContext.lookMethod)
          return .init(
            ok: false, lookedMs: 41, scroll: .init(rounds: 8, swipes: 9, ms: 6200), settleMs: 300)
        })
    }
    defer { task.cancel() }
    try await RouteHarness.waitUp(port)
    try await body(port)
    await RouteHarness.shutdown(port, task)
  }

  private func post(
    _ port: UInt16, _ path: String, _ body: String, lookMethod: String? = nil
  ) async throws -> (Int, String) {
    var request = URLRequest(url: URL(string: "http://127.0.0.1:\(port)\(path)")!)
    request.httpMethod = "POST"
    request.httpBody = Data(body.utf8)
    if let lookMethod { request.setValue(lookMethod, forHTTPHeaderField: "Look-Method") }
    let (data, response) = try await URLSession.shared.data(for: request)
    return (try XCTUnwrap(response as? HTTPURLResponse).statusCode, String(decoding: data, as: UTF8.self))
  }
}

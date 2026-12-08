import FlyingFox
import XCTest

@testable import SmixRunnerCore

// POST /scroll-screen: the body it reads, what one step is on a device with
// and without a touch screen, and that the real route hands the finger path
// to the handler /swipe-at-norm-coord hands it to.
//
// Which button of the remote an Apple TV presses for a direction is decided
// in the UI-test target, which links XCUITest and is not built here.
final class ScrollScreenRouteTests: XCTestCase {
  typealias Path = SwipeAtCoordRoute.SwipeAtCoordRequest

  private func body(_ direction: String, _ p: Path) -> Data {
    Data(
      #"{"direction":"\#(direction)","fromNx":\#(p.fromNx),"fromNy":\#(p.fromNy),"toNx":\#(p.toNx),"toNy":\#(p.toNy)}"#
        .utf8)
  }

  // where a scroll looking each way sends the finger
  private let scrolls: [(SwipeOnceRoute.Direction, Path)] = [
    (.up, Path(fromNx: 0.5, fromNy: 0.3, toNx: 0.5, toNy: 0.7)),
    (.down, Path(fromNx: 0.5, fromNy: 0.7, toNx: 0.5, toNy: 0.3)),
    (.left, Path(fromNx: 0.3, fromNy: 0.5, toNx: 0.7, toNy: 0.5)),
    (.right, Path(fromNx: 0.7, fromNy: 0.5, toNx: 0.3, toNy: 0.5)),
  ]

  func test_decode_keepsTheDirectionAndTheFourCoordinates() throws {
    var checked = 0
    for (direction, path) in scrolls {
      let req = try ScrollScreenRoute.decode(body(direction.rawValue, path))
      XCTAssertEqual(req, ScrollScreenRoute.ScrollScreenRequest(direction: direction, path: path))
      XCTAssertEqual(req.path, try SwipeAtCoordRoute.decode(body(direction.rawValue, path)))
      checked += 1
    }
    XCTAssertEqual(checked, 4)
  }

  func test_decode_aDirectionThatIsNoneOfTheFour_isRefusedByName() {
    XCTAssertThrowsError(try ScrollScreenRoute.decode(body("sideways", scrolls[0].1))) { err in
      XCTAssertEqual(err as? SwipeOnceRoute.DecodeError, .invalidDirection("sideways"))
    }
  }

  func test_decode_noDirection_isRefusedByName() {
    let noDirection = Data(#"{"fromNx":0.5,"fromNy":0.7,"toNx":0.5,"toNy":0.3}"#.utf8)
    XCTAssertThrowsError(try ScrollScreenRoute.decode(noDirection)) { err in
      XCTAssertEqual(err as? SwipeOnceRoute.DecodeError, .missingDirection)
    }
  }

  func test_decode_aMissingCoordinate_isRefusedByName() {
    let noToNy = Data(#"{"direction":"down","fromNx":0.5,"fromNy":0.7,"toNx":0.5}"#.utf8)
    XCTAssertThrowsError(try ScrollScreenRoute.decode(noToNy)) { err in
      XCTAssertEqual(err as? SwipeAtCoordRoute.DecodeError, .missingField("toNy"))
    }
  }

  func test_act_aTouchScreenSwipesThePathItWasGiven() {
    var checked = 0
    for (direction, path) in scrolls {
      let req = ScrollScreenRoute.ScrollScreenRequest(direction: direction, path: path)
      XCTAssertEqual(ScrollScreenRoute.act(req, noTouchScreen: false), .swipe(path))
      checked += 1
    }
    XCTAssertEqual(checked, 4)
  }

  func test_act_aTelevisionPressesTheArrowTowardWhereTheScrollLooks() {
    var checked = 0
    for (direction, path) in scrolls {
      let req = ScrollScreenRoute.ScrollScreenRequest(direction: direction, path: path)
      XCTAssertEqual(ScrollScreenRoute.act(req, noTouchScreen: true), .remoteArrow(direction))
      checked += 1
    }
    XCTAssertEqual(checked, 4)
    // typed once: looking down is the remote's down arrow
    let down = ScrollScreenRoute.ScrollScreenRequest(direction: .down, path: scrolls[1].1)
    XCTAssertEqual(ScrollScreenRoute.act(down, noTouchScreen: true), .remoteArrow(.down))
  }

  // MARK: - the real route

  private func freePort() async throws -> UInt16 {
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

  private func waitUp(_ port: UInt16) async throws {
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

  private func post(_ port: UInt16, _ path: String, _ body: Data) async throws -> (Int, String) {
    var req = URLRequest(url: URL(string: "http://127.0.0.1:\(port)\(path)")!)
    req.httpMethod = "POST"
    req.httpBody = body
    req.setValue("application/json", forHTTPHeaderField: "Content-Type")
    let (data, resp) = try await URLSession.shared.data(for: req)
    return ((resp as? HTTPURLResponse)?.statusCode ?? 0, String(decoding: data, as: UTF8.self))
  }

  actor Seen {
    private(set) var swipes: [Path] = []
    private(set) var arrows: [String] = []
    func swipe(_ p: Path) { swipes.append(p) }
    func arrow(_ direction: String) { arrows.append(direction) }
  }

  func test_route_handsThePathToTheHandlerTheSwipeRouteUses() async throws {
    let port = try await freePort()
    let seen = Seen()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        swipeOnceHandler: { direction, _ in
          await seen.arrow(direction)
          return true
        },
        swipeAtCoordHandler: { fromNx, fromNy, toNx, toNy in
          await seen.swipe(Path(fromNx: fromNx, fromNy: fromNy, toNx: toNx, toNy: toNy))
          return true
        }
      )
    }
    defer { runTask.cancel() }
    try await waitUp(port)

    for (direction, path) in scrolls {
      let scrolled = try await post(port, "/scroll-screen", body(direction.rawValue, path))
      XCTAssertEqual(scrolled.0, 200)
      XCTAssertEqual(scrolled.1, #"{"ok":true}"#)
      let swiped = try await post(port, "/swipe-at-norm-coord", body(direction.rawValue, path))
      XCTAssertEqual(swiped.0, 200)
    }
    let swipes = await seen.swipes
    // each path twice in a row: once from the scroll, once from the swipe
    XCTAssertEqual(swipes, scrolls.flatMap { [$0.1, $0.1] })
    XCTAssertEqual(swipes.count, 8)
    let arrows = await seen.arrows
    XCTAssertEqual(arrows, [], "a device with a touch screen presses no arrow")

    let sideways = try await post(port, "/scroll-screen", body("sideways", scrolls[0].1))
    XCTAssertEqual(sideways.0, 400)
    XCTAssertTrue(sideways.1.contains(#""error":"bad_request""#), sideways.1)
    XCTAssertTrue(sideways.1.contains("invalidDirection"), sideways.1)
    let noToNy = try await post(
      port, "/scroll-screen", Data(#"{"direction":"down","fromNx":0.5,"fromNy":0.7,"toNx":0.5}"#.utf8))
    XCTAssertEqual(noToNy.0, 400)
    XCTAssertTrue(noToNy.1.contains("missingField"), noToNy.1)
    let after = await seen.swipes
    XCTAssertEqual(after.count, 8, "a refused body reaches no handler")

    var stop = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/shutdown")!)
    stop.httpMethod = "POST"
    _ = try? await URLSession.shared.data(for: stop)
    _ = try? await runTask.value
  }

  // the host tells a route this server does not have from a route's own
  // refusal by this answer, so its status and body are pinned here
  func test_server_aPathOrMethodNoRouteServes_isABare404() async throws {
    let port = try await freePort()
    let server = SmixRunnerServer()
    let runTask = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in nil },
        swipeAtCoordHandler: { _, _, _, _ in true }
      )
    }
    defer { runTask.cancel() }
    try await waitUp(port)

    let served = "/scroll-screen"
    // one suffix away from a served path, so no route is named here
    let noSuchPath = try await post(port, served + "-is-not-served", Data("{}".utf8))
    XCTAssertEqual(noSuchPath.0, 404)
    XCTAssertEqual(noSuchPath.1, "")

    // the path is served to POST only
    let (data, resp) = try await URLSession.shared.data(
      from: URL(string: "http://127.0.0.1:\(port)\(served)")!)
    XCTAssertEqual((resp as? HTTPURLResponse)?.statusCode, 404)
    XCTAssertEqual(String(decoding: data, as: UTF8.self), "")

    // a route that answers 404 itself says so in a body
    let missed = try await post(port, "/tap", Data(#"{"selector":{"text":"x"}}"#.utf8))
    XCTAssertEqual(missed.0, 404)
    XCTAssertTrue(missed.1.contains(#""error":"not_found""#), missed.1)

    var stop = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/shutdown")!)
    stop.httpMethod = "POST"
    _ = try? await URLSession.shared.data(for: stop)
    _ = try? await runTask.value
  }
}

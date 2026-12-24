import FlyingFox
import XCTest

@testable import SmixRunnerCore

/// Records which bundle the route waited for, and until when.
private actor Asked {
  var bundles: [String] = []
  var untils: [Date] = []
  func add(_ bundle: String, _ until: Date) {
    bundles.append(bundle)
    untils.append(until)
  }
}

final class AppLaunchedRouteTests: XCTestCase {

  private func json(_ resp: HTTPResponse) async throws -> [String: Any] {
    let data = try await resp.bodyData
    return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
  }

  private func waiter(_ asked: Asked, says word: String) -> SmixRunnerServer.AppRunningWaiter {
    { bundle, until in
      await asked.add(bundle, until)
      return word
    }
  }

  func test_aLaunchWithNoFrontWaitsForTheLaunchedAppAndNamesIt() async throws {
    let asked = Asked()
    let sent = Date()
    let resp = await AppLaunchedRoute.answer(
      Data(#"{"bundleId":"com.example.app"}"#.utf8), alive: nil,
      waiter: waiter(asked, says: "running-foreground"))
    let answered = Date()
    let untils = await asked.untils
    let until = try XCTUnwrap(untils.first)
    XCTAssertGreaterThanOrEqual(until, sent.addingTimeInterval(5))
    XCTAssertLessThanOrEqual(until, answered.addingTimeInterval(5))
    XCTAssertEqual(resp.statusCode, .ok)
    let said = try await json(resp)
    XCTAssertEqual(said["seen"] as? String, "running-foreground")
    XCTAssertEqual(said["of"] as? String, "com.example.app")
    let bundles = await asked.bundles
    XCTAssertEqual(bundles, ["com.example.app"])
  }

  func test_aLaunchWithAFrontWaitsForTheFrontAndMarksTheLaunchedAppAlive() async throws {
    let asked = Asked()
    let alive = AppAliveCache()
    await alive.markDead(bundleId: "com.example.app")
    let resp = await AppLaunchedRoute.answer(
      Data(#"{"bundleId":"com.example.app","front":"com.apple.Preferences"}"#.utf8),
      alive: alive, waiter: waiter(asked, says: "running-background"))
    let said = try await json(resp)
    XCTAssertEqual(said["seen"] as? String, "running-background")
    XCTAssertEqual(said["of"] as? String, "com.apple.Preferences")
    let bundles = await asked.bundles
    XCTAssertEqual(bundles, ["com.apple.Preferences"])
    let suppressed = await alive.isSuppressed(bundleId: "com.example.app")
    XCTAssertFalse(suppressed, "the launched app is marked alive, not the front")
  }

  func test_aFrontThatIsNoBundleIdIsRefused() async throws {
    let asked = Asked()
    for body in [#"{"bundleId":"a.b","front":""}"#, #"{"bundleId":"a.b","front":3}"#] {
      let resp = await AppLaunchedRoute.answer(
        Data(body.utf8), alive: nil, waiter: waiter(asked, says: "running-foreground"))
      XCTAssertEqual(resp.statusCode, .badRequest, body)
    }
    let bundles = await asked.bundles
    XCTAssertEqual(bundles, [])
  }

  func test_aRunnerThatCannotWaitSaysNotAskedAboutTheFront() async throws {
    let resp = await AppLaunchedRoute.answer(
      Data(#"{"bundleId":"com.example.app","front":"com.apple.Preferences"}"#.utf8),
      alive: nil, waiter: nil)
    let said = try await json(resp)
    XCTAssertEqual(said["seen"] as? String, "not-asked")
    XCTAssertEqual(said["of"] as? String, "com.apple.Preferences")
  }
}

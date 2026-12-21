import FlyingFox
import Foundation

/// `POST /app/launched`: the host launched `bundleId` itself. The runner
/// marks it alive, waits for `front` (the launched app when none is sent)
/// to be in front, and answers XCUITest's word with the bundle it is about.
public enum AppLaunchedRoute {
  public static func answer(
    _ body: Data,
    alive: AppAliveCache?,
    waiter: SmixRunnerServer.AppRunningWaiter?
  ) async -> HTTPResponse {
    guard
      let root = try? JSONSerialization.jsonObject(with: body) as? [String: Any],
      let bundleId = root["bundleId"] as? String, !bundleId.isEmpty
    else {
      return SessionRoute.badRequest(reason: "expected {\"bundleId\": \"<id>\"}")
    }
    let front: String
    switch root["front"] {
    case nil, is NSNull: front = bundleId
    case let named as String where !named.isEmpty: front = named
    default:
      return SessionRoute.badRequest(reason: "`front` names a bundle id when it is sent")
    }
    await alive?.markAlive(bundleId: bundleId)
    let seen = await waiter?(front, 5) ?? "not-asked"
    // strings and a bool always serialize
    let said = try! JSONSerialization.data(
      withJSONObject: ["ok": true, "seen": seen, "of": front], options: [.sortedKeys])
    return HTTPResponse(
      statusCode: .ok, headers: [.contentType: "application/json"], body: said)
  }
}

import FlyingFox
import Foundation

/// `POST /app/launched`: the host launched `bundleId` itself. The runner
/// marks it alive, waits for `front` (the launched app when none is sent)
/// to be in front, and answers XCUITest's word with the bundle it is about.
///
/// XCUITest serves one request at a time, and another client's tree read has
/// held it for 64 s while the app was being started. The time in line counts
/// toward `answerWithinMs`, and past it the answer is `notAnswered`.
public enum AppLaunchedRoute {
  /// How long an app is looked for in front, counted from the request's
  /// arrival.
  public static let lookForMs: Int = 5000
  /// A look whose turn comes this soon after the arrival has its whole time,
  /// counted from its turn.
  public static let promptMs: Int = 500
  /// How long after its arrival a request is answered at the latest: a whole
  /// look, and what is left for the state read after it. The host's
  /// `APP_LAUNCHED_MS` is this number.
  public static let answerWithinMs: Int = 7000
  /// The word for "whether the app is in front was not read in time".
  public static let notAnswered = "not-answered"

  static let lookFor = TimeInterval(lookForMs) / 1000

  /// One look once its turn has come: `wait` for the app to be in front, then
  /// its `state`. A look whose time went by in line has only what is left
  /// until `until`. An app it sees in front is in front; any other state may
  /// be a slow start that a whole look would have waited for, so it answers
  /// `notAnswered`. One nobody waits for any more asks nothing.
  public static func look(
    until: Date, now: Date = Date(), wait: (TimeInterval) -> Void, state: () -> String
  ) -> String {
    if Task.isCancelled { return notAnswered }
    let left = until.timeIntervalSince(now)
    let whole = lookFor - left <= TimeInterval(promptMs) / 1000
    if whole {
      wait(lookFor)
    } else if left > 0 {
      wait(left)
    }
    let saw = state()
    return whole || saw == "running-foreground" ? saw : notAnswered
  }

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
    let until = Date().addingTimeInterval(lookFor)
    await alive?.markAlive(bundleId: bundleId)
    let seen: String
    if let waiter {
      seen = await firstWord { await waiter(front, until) }
    } else {
      seen = "not-asked"
    }
    // strings and a bool always serialize
    let said = try! JSONSerialization.data(
      withJSONObject: ["ok": true, "seen": seen, "of": front], options: [.sortedKeys])
    return HTTPResponse(
      statusCode: .ok, headers: [.contentType: "application/json"], body: said)
  }

  /// What `look` says, or `notAnswered` once `answerWithinMs` has passed. The
  /// look is then cancelled and left behind: a call into XCUITest cannot be
  /// ended, so waiting for it would have no bound.
  private static func firstWord(_ look: @escaping @Sendable () async -> String) async -> String {
    let (words, said) = AsyncStream.makeStream(of: String.self)
    let looking = Task { said.yield(await look()) }
    let clock = Task {
      try await Task.sleep(nanoseconds: UInt64(answerWithinMs) * 1_000_000)
      said.yield(notAnswered)
    }
    defer {
      looking.cancel()
      clock.cancel()
    }
    for await word in words { return word }
    return notAnswered
  }
}

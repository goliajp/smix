import FlyingFox
import XCTest

@testable import SmixRunnerCore

/// What the stand-in XCUITest did, and the hold a tree read has on it.
private final class Automation: @unchecked Sendable {
  private let lock = NSLock()
  private var looks = 0
  private var trees = 0
  private var open = false
  private var untils: [Date] = []
  private var state = "running-foreground"

  var looked: Int { lock.withLock { looks } }
  var treesHeld: Int { lock.withLock { trees } }
  var until: Date? { lock.withLock { untils.last } }
  func look() -> String {
    lock.withLock {
      looks += 1
      return state
    }
  }
  func asked(until: Date) { lock.withLock { untils.append(until) } }
  func show(_ seen: String) { lock.withLock { state = seen } }
  func letGo() { lock.withLock { open = true } }

  /// Keeps the main thread until `letGo`, or 90 s; then no tree is held any
  /// more, so a launch read that waited in line still answers.
  func hold() {
    lock.withLock { trees += 1 }
    let end = Date().addingTimeInterval(90)
    while Date() < end, !lock.withLock({ open }) { Thread.sleep(forTimeInterval: 0.02) }
    letGo()
  }
}

/// XCUITest answers one request at a time. Another client's tree read that
/// does not come back must not keep the read after a launch past its bound.
final class LaunchReadBesideATreeTests: XCTestCase {

  private func waiter(_ automation: Automation) -> SmixRunnerServer.AppRunningWaiter {
    { _, until in
      automation.asked(until: until)
      return await SmixRunnerServer.onMain {
        AppLaunchedRoute.look(until: until, wait: { _ in }, state: { automation.look() })
      }
    }
  }

  private func launched(_ port: UInt16) async throws -> [String: Any] {
    var ask = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/app/launched")!)
    ask.httpMethod = "POST"
    ask.httpBody = Data(#"{"bundleId":"com.example.app"}"#.utf8)
    ask.timeoutInterval = 180
    let (body, _) = try await URLSession.shared.data(for: ask)
    return try XCTUnwrap(JSONSerialization.jsonObject(with: body) as? [String: Any])
  }

  /// The look ends 5 s after the request reached the runner, which is
  /// between its sending and its answer.
  private func assertLookEnds(_ until: Date?, sent: Date, answered: Date) throws {
    let until = try XCTUnwrap(until)
    XCTAssertGreaterThanOrEqual(until, sent.addingTimeInterval(5))
    XCTAssertLessThanOrEqual(until, answered.addingTimeInterval(5))
  }

  private func serving(
    _ automation: Automation, _ body: (UInt16) async throws -> Void
  ) async throws {
    let port = try await RouteHarness.freePort()
    let server = SmixRunnerServer()
    let run = Task {
      try await server.runForever(
        port: port,
        tapHandler: { _, _ in .notFound },
        snapshotHandler: { _ in
          await SmixRunnerServer.onMain { automation.hold() }
          return nil
        },
        // `/app/launched` is registered with these; none of them is asked
        sessionHandlers: SmixRunnerServer.SessionHandlers(
          open: { _ in fatalError("asked") }, close: { _ in fatalError("asked") },
          renew: { _ in fatalError("asked") }, closeAll: { fatalError("asked") },
          relaunchApp: { _ in fatalError("asked") }, list: { fatalError("asked") },
          diagnostic: { fatalError("asked") }, terminateApp: { _ in fatalError("asked") },
          launchApp: { _ in fatalError("asked") }),
        appRunningWaiter: waiter(automation))
    }
    try await RouteHarness.waitUp(port)
    let trees = (0..<3).map { _ in
      Task {
        while !Task.isCancelled {
          _ = try? await URLSession.shared.data(from: URL(string: "http://127.0.0.1:\(port)/tree")!)
        }
      }
    }
    while automation.treesHeld == 0 { try await Task.sleep(nanoseconds: 10_000_000) }
    try await body(port)
    trees.forEach { $0.cancel() }
    await RouteHarness.shutdown(port, run)
  }

  func test_theReadAfterALaunchEndsWhileAnotherClientKeepsAskingForTheTree() async throws {
    let automation = Automation()
    try await serving(automation) { port in
      let sent = Date()
      let said = try await launched(port)
      let answered = Date()
      XCTAssertEqual(automation.treesHeld, 1, "the first tree read still has the main thread")
      automation.letGo()
      XCTAssertLessThan(answered.timeIntervalSince(sent), 60, "the read waited for the tree")
      XCTAssertEqual(said["seen"] as? String, "not-answered")
      XCTAssertEqual(said["of"] as? String, "com.example.app")
      try assertLookEnds(automation.until, sent: sent, answered: answered)

      // the trees now come and go, and the next launch is read
      let next = try await launched(port)
      XCTAssertEqual(next["seen"] as? String, "running-foreground")
      XCTAssertEqual(automation.looked, 1, "the look nobody waits for was not made")
    }
  }

  /// The launch is very slow and succeeds in the end. The tree is given up
  /// after 1.5 s, so the look has its turn late, or on a slow machine not at
  /// all; the app is in the background at that read and in front afterwards.
  /// `running-background` would fail the launch on the host.
  func test_aSlowLaunchReadLateBehindATreeIsNotSaidToBeInTheBackground() async throws {
    let automation = Automation()
    automation.show("running-background")
    try await serving(automation) { port in
      let release = Task {
        while automation.until == nil { try await Task.sleep(nanoseconds: 10_000_000) }
        try await Task.sleep(nanoseconds: 1_500_000_000)
        automation.letGo()
      }
      let sent = Date()
      let said = try await launched(port)
      let answered = Date()
      try await release.value
      XCTAssertEqual(said["seen"] as? String, "not-answered")
      try assertLookEnds(automation.until, sent: sent, answered: answered)

      automation.show("running-foreground")
      let next = try await launched(port)
      XCTAssertEqual(next["seen"] as? String, "running-foreground")
    }
  }
}

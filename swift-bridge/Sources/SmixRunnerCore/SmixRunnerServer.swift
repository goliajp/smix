import FlyingFox
import Foundation

#if canImport(CoreGraphics)
import CoreGraphics
#endif

// Wraps FlyingFox HTTPServer so the XCUITest runner does not need to import
// FlyingFox directly — it links SmixRunnerCore only. Subsequent checkpoints
// register more routes on this server (screenshot/swipe/...).


public actor SmixRunnerServer {
  /// Set inside every route handler via
  /// `SmixRunnerServer.$currentContext.withValue(ctx) { handler() }`.
  /// Handlers read this when they need per-request bundle / activate
  /// info. Uses `@TaskLocal` because handler closures are captured at
  /// server construction time in SmixRunnerUITests.swift —
  /// changing 20+ typealias signatures to thread context explicitly
  /// would be an invasive refactor with no wire-level benefit. Task-
  /// local scoped-mutation gives every handler read access to the
  /// current-request context without touching closure signatures.
  @TaskLocal public static var currentContext: RequestContext = .default

  /// Task-local sim-health publisher. `runForever` sets
  /// this via `.withValue` before dispatching each request; the
  /// `guardedResponse` wrapper reads it and attaches the
  /// `X-Sim-Health` response header on the way out. `nil` when the
  /// caller opted out — no header is emitted and SDKs cope.
  @TaskLocal public static var currentSimHealth: SimHealthPublisher? = nil

  /// Task-local app-alive cache. Routes on the
  /// request-with-target path (`/tree`, `/system-popups`, etc.) read
  /// this to short-circuit XCUITest when a bundle is known-dead.
  @TaskLocal public static var currentAppAliveCache: AppAliveCache? = nil

  /// Task-local popup pacer for the `/system-popups` route middleware.
  @TaskLocal public static var currentPopupPacer: PopupPacer? = nil

  /// Canonical main-actor hop for XCUITest APIs that require
  /// it (activate / launch / terminate on iOS 26+ SDK). Any new
  /// XCUITest call added to the runner must be categorized:
  ///
  /// - **Main-actor-isolated** (activate/launch/terminate/setOrientation
  ///   /setAlertHandler on iOS 26+) → route through this helper.
  /// - **Sendable** (snapshot, descendants, isHittable, frame reads) →
  ///   call directly.
  ///
  /// XCUITest requires `.activate()` to be dispatched on the main
  /// thread on iOS 26+ SDKs; calling it off the main async continuation
  /// raises `NSInternalInconsistencyException`. This helper hops on.
  public static func onMain<T: Sendable>(_ body: @MainActor () -> T) async -> T {
    await MainActor.run { body() }
  }

  /// Closure that the UITest target provides
  /// to categorize why `snapshotHandler` returned nil (or the tree
  /// query threw). Returns a categorized `AppUnavailableReason`
  /// value. `nil` bundle id → the caller should return `.unknown`.
  ///
  /// The UITest target reads `XCUIApplication.state` and
  /// `~/Library/Logs/DiagnosticReports/` for the given bundle id (both
  /// XCTest-scope APIs, not accessible from `SmixRunnerCore` directly)
  /// to discriminate `crashed-during-init` vs `alive-but-tree-empty`.
  /// The closure runs on demand from the `/tree` handler, so
  /// runtime cost is per-failure only.
  public typealias UnavailableReasonInferer = @Sendable (String?) async -> AppUnavailableReason

  /// Task-local inference closure. Set by
  /// `runForever` when the UITest target provides one; `nil` opts
  /// out — UITest targets that don't know about categorization
  /// get the `.unknown` fallback.
  @TaskLocal public static var currentUnavailableReasonInferer: UnavailableReasonInferer? = nil

  /// Has XCUITest look for the named app in front until the given moment, and
  /// answers `AppLaunchedRoute.look`'s word. It is cancelled once nobody waits
  /// for its answer. The UITest target implements it; `nil` opts out and
  /// `/app/launched` does not wait.
  public typealias AppRunningWaiter = @Sendable (String, Date) async -> String

  @TaskLocal public static var currentAppRunningWaiter: AppRunningWaiter? = nil

  public init() {}

  // Single point of HTTPServer construction. The runner port must be
  // localhost-only; FlyingFox's `HTTPServer(port:)` shorthand binds
  // IPv6 wildcard `::` (= all interfaces, LAN-reachable, real compliance bug).
  // We bind IPv4 127.0.0.1 explicitly because the SDK `RunnerClient` connects
  // via `127.0.0.1` (IPv4); the FlyingFox `.loopback(port:)` shorthand returns
  // IPv6 ::1 only, which IPv4 clients cannot reach (separate kernel addresses).
  // Tests use port 0 to probe the actual bound address via `server.listeningAddress`.
  internal static func makeServer(port: UInt16) -> HTTPServer {
    // `inet(ip4:port:)` throws only on malformed IP strings; "127.0.0.1" is a
    // compile-time constant so the failure case is unreachable.
    let addr = try! sockaddr_in.inet(ip4: "127.0.0.1", port: port)
    return HTTPServer(address: addr, timeout: handlerTimeoutSeconds)
  }

  /// How long a handler may run before FlyingFox answers 500 in its place.
  /// FlyingFox's default is 15 s, and on a slow simulator one XCUITest query
  /// alone took 18 s: the step failed on a clock neither the route nor the
  /// host had chosen, and the handler's own answer was thrown away. The host
  /// decides how long to wait for each route; this only has to outlast the
  /// longest of those waits, and the host's route table says the same number
  /// (`SERVER_HANDLER_TIMEOUT_MS`).
  public static let handlerTimeoutSeconds: TimeInterval = 600

  enum ServerLoopError: Error, CustomStringConvertible {
    case serverEndedUnexpectedly
    case serverFailed(String)
    var description: String {
      switch self {
      case .serverEndedUnexpectedly:
        return "server.run() ended without a shutdown or restart signal"
      case .serverFailed(let detail):
        return "server.run() failed: \(detail)"
      }
    }
  }

  private enum RunOutcome {
    case restarted
    case shutdownStopped
    case failed(any Error)
  }

  // `Sendable` so it can be a task-group element result — the run
  // failure is carried as text (a thrown `any Error` is not Sendable).
  private enum RunEvent: Sendable {
    case runEnded(errorText: String?)
    case restartFired
    case waitCancelled
  }

  /// Run `server` until `shutdownSignal` fires, re-binding it on the same
  /// actor each time `restartSignal` fires.
  ///
  /// - Shutdown: `stop(timeout: 0)` then this returns normally — the
  ///   byte-identical exit-0 path `test_runForever` relies on. Observably
  ///   identical to the pre-C2 single-shot server.
  /// - Restart (`POST /soft-cycle`): `stop(timeout: restartGraceSeconds)`
  ///   — a grace window so the in-flight `/soft-cycle` response flushes
  ///   before the socket closes (FlyingFox `stop` closes the *listening*
  ///   socket and completes the request-decode, but leaves the in-flight
  ///   connection's response write to finish, then drains within the
  ///   grace) — after which the loop re-enters `server.run()` (FlyingFox
  ///   `guard state == nil` passes post-stop, `SO_REUSEADDR` rebinds,
  ///   routes persist in `handlers`). The host process is never torn
  ///   down.
  static func runServerLoop(
    _ server: HTTPServer,
    shutdownSignal: ShutdownSignal,
    restartSignal: RestartSignal,
    serviceStart: ServiceStart,
    restartGraceSeconds: TimeInterval = 5.0
  ) async throws {
    try await withThrowingTaskGroup(of: Void.self) { group in
      // Long-lived shutdown observer: parked exactly once, resolved only
      // by a real /shutdown. Stops the server hard (timeout 0), identical
      // to the pre-C2 teardown, then ends the loop.
      group.addTask {
        await shutdownSignal.wait()
        await server.stop(timeout: 0)
      }
      // Run/restart driver.
      group.addTask {
        while true {
          await serviceStart.mark()
          switch await Self.runUntilRestartOrStop(
            server: server,
            shutdownSignal: shutdownSignal,
            restartSignal: restartSignal,
            restartGraceSeconds: restartGraceSeconds
          ) {
          case .restarted:
            continue
          case .shutdownStopped:
            return
          case .failed(let error):
            throw error
          }
        }
      }
      do {
        try await group.next()
      } catch {
        group.cancelAll()
        throw error
      }
      group.cancelAll()
    }
  }

  private static func runUntilRestartOrStop(
    server: HTTPServer,
    shutdownSignal: ShutdownSignal,
    restartSignal: RestartSignal,
    restartGraceSeconds: TimeInterval
  ) async -> RunOutcome {
    await withTaskGroup(of: RunEvent.self) { inner in
      inner.addTask {
        do {
          try await server.run()
          return .runEnded(errorText: nil)
        } catch {
          return .runEnded(errorText: "\(error)")
        }
      }
      inner.addTask {
        if await restartSignal.wait() {
          await server.stop(timeout: restartGraceSeconds)
          return .restartFired
        }
        return .waitCancelled
      }

      var restarted = false
      var runErrorText: String?
      // First decisive event, then drain the loser so the group tears
      // down without a leaked child.
      if let first = await inner.next() {
        switch first {
        case .restartFired: restarted = true
        case .runEnded(let text): runErrorText = text
        case .waitCancelled: break
        }
      }
      inner.cancelAll()
      while let ev = await inner.next() {
        switch ev {
        case .restartFired: restarted = true
        case .runEnded(let text): if runErrorText == nil { runErrorText = text }
        case .waitCancelled: break
        }
      }

      if restarted { return .restarted }
      if await shutdownSignal.didFire { return .shutdownStopped }
      if let text = runErrorText {
        return .failed(ServerLoopError.serverFailed(text))
      }
      return .failed(ServerLoopError.serverEndedUnexpectedly)
    }
  }

  // DispatchTime delta → ms (truncates fractional). Shared by tap
  // (TapStages) and keyboard (KeyboardOutcome.success) timing paths in the
  // UITest closure.
  public static func msBetween(_ start: DispatchTime, _ end: DispatchTime) -> UInt32 {
    let nanos = end.uptimeNanoseconds &- start.uptimeNanoseconds
    return UInt32(min(nanos / 1_000_000, UInt64(UInt32.max)))
  }

  // Server-side route guard — the structural backstop against a route
  // error taking the whole runner down.
  //
  // The runner's route closures call into the UITest target's handler
  // closures, which in turn drive XCUITest. When a resolved element
  // vanishes mid-interaction XCUITest fails the running test
  // (`element.tap()` → "Failed to get matching snapshot: No matches
  // found"). An ObjC trampoline turns that into a thrown Swift Error;
  // this guard then ensures such an error — or ANY error the response
  // builder raises — never escapes the route closure into FlyingFox and
  // from there into `runForever`'s withThrowingTaskGroup, which would
  // re-throw it and terminate `test_runForever`, restarting the runner.
  //
  // Contract: on success the builder's HTTPResponse is returned
  // byte-identical; on throw the route's own error envelope `fallback`
  // is returned and the error is swallowed. No XCUI / XCTest here, so
  // this stays unit-decidable in SmixRunnerCore.
  public static func guardedResponse(
    fallback: HTTPResponse,
    _ build: () async throws -> HTTPResponse
  ) async -> HTTPResponse {
    var raw: HTTPResponse
    let stages = RouteStages()
    do {
      raw = try await RouteStages.$current.withValue(stages) { try await build() }
    } catch {
      // Surface the caught exception type+reason to stderr so modal-overlay
      // side-effects stay diagnosable (e.g. a snapshot 500 on the dashboard
      // after a `+load` swizzle) instead of being silently swallowed.
      FileHandle.standardError.write(
        Data("smix-runner: guardedResponse caught: \(error)\n".utf8))
      raw = fallback
    }
    // Attach the X-Sim-Health header to every response the guard emits.
    // The task-local publisher is set per-request by runForever's
    // wrapping context; a nil publisher means the runner opted out and
    // no header is emitted.
    if let timed = stages.value { raw = await withHeader(raw, name: RouteStages.header, value: timed) }
    raw = await withHeader(raw, name: RouteStages.aimHeader, value: "frame, space")
    if let publisher = Self.currentSimHealth {
      let state = await publisher.snapshot()
      return await withHeader(raw, name: "X-Sim-Health", value: state.rawValue)
    }
    return raw
  }

  /// [`guardedResponse`] with the request's `App-Bundle-Id` /
  /// `App-Activate` / `Session-Id` headers set as `currentContext`, and a
  /// query on an app in the background refused at once (`ForegroundGate`).
  public static func contextGuardedResponse(
    request: HTTPRequest,
    fallback: HTTPResponse,
    _ build: () async throws -> HTTPResponse
  ) async -> HTTPResponse {
    let ctx = RequestContext.from(headers: request.headers)
    return await Self.$currentContext.withValue(ctx) {
      if ForegroundGate.holds(request, context: ctx),
         let seen = await ForegroundGate.installed?(ctx) {
        return ForegroundGate.refusal(seen)
      }
      return await guardedResponse(fallback: fallback, build)
    }
  }

  public func runForever(
    port: UInt16,
    tapHandler: @escaping TapHandler,
    snapshotHandler: @escaping SnapshotHandler,
    fillHandler: FillHandler? = nil,
    clearHandler: ClearHandler? = nil,
    pressKeyHandler: PressKeyHandler? = nil,
    findHandler: FindHandler? = nil,
    systemPopupsHandler: SystemPopupsHandler? = nil,
    systemPopupActionHandler: SystemPopupActionHandler? = nil,
    foregroundHandler: ForegroundHandler? = nil,
    backHandler: BackHandler? = nil,
    swipeOnceHandler: SwipeOnceHandler? = nil,
    hideKeyboardHandler: HideKeyboardHandler? = nil,
    inputTextHandler: InputTextHandler? = nil,
    tapAtCoordHandler: TapAtCoordHandler? = nil,
    hittableHandler: HittableHandler? = nil,
    tapByIdHandler: TapByIdHandler? = nil,
    findTextByOcrHandler: FindTextByOcrHandler? = nil,
    screenshotHandler: ScreenshotHandler? = nil,
    swipeAtCoordHandler: SwipeAtCoordHandler? = nil,
    pinchHandler: PinchHandler? = nil,
    dragHandler: DragHandler? = nil,
    setOrientationHandler: SetOrientationHandler? = nil,
    crownHandler: CrownHandler? = nil,
    recordHandlers: RecordHandlers? = nil,
    selectResolveHandler: SelectResolveHandler? = nil,
    sessionHandlers: SessionHandlers? = nil,
    /// Per-session `/system-popups` pacer. `nil` opts out
    /// (legacy unlimited behavior).
    popupPacer: PopupPacer? = nil,
    /// App-alive cache. `nil` opts out (no short-circuit
    /// on XCTIssue "Application not running").
    appAliveCache: AppAliveCache? = nil,
    /// Publisher for the `X-Sim-Health` response header.
    /// `nil` opts out (no header emitted).
    simHealthPublisher: SimHealthPublisher? = nil,
    /// Closure the /tree route consults to
    /// categorize why a snapshot returned nil. UITest target
    /// implements via `XCUIApplication.state` + .ips scan. `nil` opts
    /// out and falls back to an `.aliveButTreeEmpty` best-guess.
    unavailableReasonInferer: UnavailableReasonInferer? = nil,
    /// What `/app/launched` waits with; `nil`, it does not wait.
    appRunningWaiter: AppRunningWaiter? = nil,
    /// App-rebind half of `POST /soft-cycle`. `nil` opts out (the route
    /// is not registered; `smix runner cycle` then always hard-cycles).
    softCycleHandler: SoftCycleHandler? = nil,
    /// `nil` opts out: the route is not registered and the
    /// mismatch it exists to measure stays unmeasurable.
    coordinateSpaceHandler: CoordinateSpaceHandler? = nil,
    keyboardStateHandler: KeyboardStateHandler? = nil
  ) async throws {
    let server = Self.makeServer(port: port)
    let shutdownSignal = ShutdownSignal()
    let restartSignal = RestartSignal()
    let serviceStart = ServiceStart()

    await registerServerControlRoutes(
      server: server,
      selectResolveHandler: selectResolveHandler,
      sessionHandlers: sessionHandlers,
      softCycleHandler: softCycleHandler,
      coordinateSpaceHandler: coordinateSpaceHandler,
      shutdownSignal: shutdownSignal,
      restartSignal: restartSignal,
      serviceStart: serviceStart
    )
    await registerTapAndTreeRoutes(
      server: server,
      tapHandler: tapHandler,
      snapshotHandler: snapshotHandler
    )
    await registerTextAndFindRoutes(
      server: server,
      fillHandler: fillHandler,
      clearHandler: clearHandler,
      pressKeyHandler: pressKeyHandler,
      findHandler: findHandler,
      keyboardStateHandler: keyboardStateHandler
    )
    await registerSystemPopupsRoutes(
      server: server,
      systemPopupsHandler: systemPopupsHandler,
      systemPopupActionHandler: systemPopupActionHandler
    )
    await registerNavigationRoutes(
      server: server,
      foregroundHandler: foregroundHandler,
      backHandler: backHandler,
      swipeOnceHandler: swipeOnceHandler
    )
    await registerElementGesturesRoutes(
      server: server,
      tapAtCoordHandler: tapAtCoordHandler,
      hittableHandler: hittableHandler,
      tapByIdHandler: tapByIdHandler
    )
    await registerScreenGesturesRoutes(
      server: server,
      findTextByOcrHandler: findTextByOcrHandler,
      screenshotHandler: screenshotHandler,
      swipeAtCoordHandler: swipeAtCoordHandler,
      swipeOnceHandler: swipeOnceHandler,
      pinchHandler: pinchHandler,
      dragHandler: dragHandler
    )
    await registerDeviceActionsRoutes(
      server: server,
      hideKeyboardHandler: hideKeyboardHandler,
      inputTextHandler: inputTextHandler,
      setOrientationHandler: setOrientationHandler,
      crownHandler: crownHandler
    )
    await registerRecordingRoutes(
      server: server,
      recordHandlers: recordHandlers
    )
    // Run the server in a restart loop (`runServerLoop`). /shutdown fires
    // `shutdownSignal` → `stop(timeout: 0)` → the loop returns → this
    // returns → test_runForever returns → XCTest exit 0 (byte-identical to
    // the pre-C2 single-shot path). /soft-cycle fires `restartSignal` →
    // `stop(timeout: grace)` → the loop re-runs the SAME server on the
    // SAME actor (host never torn down). A genuine server failure with
    // neither signalled is re-thrown, exactly as before. Never signalled →
    // the loop blocks in `server.run()` forever, as it always has.
    //
    // Set the runtime-scoped actors as task-locals so every request
    // handler (spawned as child tasks by FlyingFox) inherits them via
    // Swift's structured concurrency propagation. nil values mean
    // header-less / floor-less behavior.
    try await Self.$currentSimHealth.withValue(simHealthPublisher) {
    try await Self.$currentAppAliveCache.withValue(appAliveCache) {
    try await Self.$currentPopupPacer.withValue(popupPacer) {
    try await Self.$currentUnavailableReasonInferer.withValue(unavailableReasonInferer) {
    try await Self.$currentAppRunningWaiter.withValue(appRunningWaiter) {
      try await Self.runServerLoop(
        server,
        shutdownSignal: shutdownSignal,
        restartSignal: restartSignal,
        serviceStart: serviceStart
      )
    }}}}}
  }
}

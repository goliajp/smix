import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerServerControlRoutes(
    server: HTTPServer,
    selectResolveHandler: SelectResolveHandler?,
    sessionHandlers: SessionHandlers?,
    softCycleHandler: SoftCycleHandler?,
    coordinateSpaceHandler: CoordinateSpaceHandler?,
    shutdownSignal: ShutdownSignal,
    restartSignal: RestartSignal,
    serviceStart: ServiceStart
  ) async {
    // The extended /health body is what lets the CLI detect on-disk
    // runner version drift — without it the runner never tells the CLI
    // which version it is. The version comes from the
    // TEST_RUNNER_SMIX_RUNNER_VERSION env var (forwarded by the Rust
    // side of `smix runner up`); uptime is measured from here, and
    // startedAtMs from the last time the service began serving, which a
    // restart in place moves while these routes stay registered.
    // sessionsOpen / activationsTotal are placeholders reporting 0 so
    // the wire shape stays stable.
    // LONGEST WAIT /health: 0 ms
    let health = HealthRoute.Answer(serviceStart: serviceStart)
    await server.appendRoute("GET /health") { _ in await health.response() }

    // LONGEST WAIT /accessibility: 0 ms
    await server.appendRoute("GET /accessibility") { _ in await AccessibilityRoute.response() }

    // GET /coordinate-space. Read-only: it synthesises nothing.
    if let coordinateSpaceHandler {
      // LONGEST WAIT /coordinate-space: 0 ms
      await server.appendRoute("GET /coordinate-space") { request in
        // Reads the app under test — `app.frame` is half of what it
        // reports — so it goes through the same context guard every
        // route that touches the app does. Answering about whichever
        // app the runner happened to boot with would make the numbers
        // describe a different screen than the caller is asking about,
        // which is precisely the class of mistake this route exists to
        // expose.
        return await Self.contextGuardedResponse(
          request: request,
          fallback: CoordinateSpaceRoute.unavailable()
        ) {
          // The probe point is a query parameter with a default rather
          // than a required one: the two frames are the answer most of
          // the time, and demanding coordinates to read them back would
          // make the simplest question the hardest to ask.
          let q = request.query
          let nx = Double(q["nx"] ?? "") ?? 0.5
          let ny = Double(q["ny"] ?? "") ?? 0.5
          let r = await coordinateSpaceHandler(nx, ny)
          return CoordinateSpaceRoute.response(
            body: CoordinateSpaceRoute.body(
              appFrame: r.appFrame,
              snapshotRootFrame: r.snapshotRootFrame,
              deviceOrientation: r.deviceOrientation,
              eventRecordOrientation: r.eventRecordOrientation,
              stampStrategy: r.stampStrategy,
              nx: nx, ny: ny,
              resolvedPoint: r.resolvedPoint))
        }
      }
    }

    // Register /select/resolve* routes when handler provided.
    if let selectResolveHandler {
      await Self.registerSelectResolveRoutes(server: server, handler: selectResolveHandler)
    }

    // Register /session/* routes when handlers provided.
    if let sessionHandlers {
      await Self.registerSessionRoutes(server: server, handlers: sessionHandlers)
    }
    // Graceful teardown. The handler MUST NOT `await server.stop()`
    // inline: stop() re-enters the same HTTPServer actor that server.run() is
    // executing on (deadlock), and the response must be sent before the socket
    // closes. So it only fires the one-shot signal + returns immediately; the
    // stop-observer task below performs `server.stop()` out of band.
    // OK MEANS: bookkeeping — the runner was asked to stop serving; it keeps no device state.
    // LONGEST WAIT /shutdown: 0 ms
    await server.appendRoute("POST /shutdown") { _ in
      await shutdownSignal.fire()
      return ShutdownRoute.response()
    }
    // In-process cycle. Rebind the app FIRST (server still up, so the
    // handler drives XCUITest through the surviving host), then fire the
    // restart signal to bounce FlyingFox. The bounce runs `stop` with a
    // grace window (see `runServerLoop`) so this response flushes before
    // the socket closes; the host-side CLI re-confirms recovery with a
    // follow-up `GET /health`. Registered only when a handler is wired.
    if let softCycleHandler {
      // OK MEANS: outcome — the app under test was rebound and the rebind reported what it found.
      // LONGEST WAIT /soft-cycle: 60000 ms — XCUIApplication.terminate() then launch()
      await server.appendRoute("POST /soft-cycle") { _ in
        let start = DispatchTime.now()
        let outcome = await softCycleHandler()
        await restartSignal.fire()
        let ms = Self.msBetween(start, DispatchTime.now())
        return SoftCycleRoute.response(
          rebound: outcome.rebound,
          mode: outcome.mode,
          wallMs: ms
        )
      }
    }
  }
}

import FlyingFox
import Foundation

extension SmixRunnerServer {
  /// Register `/session/open`, `/session/close`,
  /// `/session/renew-activation`. Session-lifecycle handlers exist to
  /// avoid an activation storm: consumers open once, run their entire
  /// flow against the cached binding, and close on exit. The
  /// per-request `App-Activate: true` path remains available
  /// (rate-limited) for consumers that do not use sessions.
  public static func registerSessionRoutes(
    server: HTTPServer,
    handlers: SessionHandlers
  ) async {
    // The host launched the app itself (simctl), and XCUITest learns of a
    // new process on its own time: on a slow CI machine the app was in
    // front for a second before XCUITest saw it, and the flow's next tree
    // read was answered "not running" about an app on screen (a corpus
    // run, 2026-10-11, both attempts; the simulator log has the new
    // process running-active-Visible from 14:40:44.74 and XCUITest's daemon
    // handling its first notification at 14:40:45.75). This waits until
    // XCUITest sees it in front, and forgets anything recorded about it
    // not running.
    // OK MEANS: reading — says which state XCUITest sees the app in, after waiting for it to be in front; nothing on the device was touched.
    // LONGEST WAIT /app/launched: 5000 ms — XCUIApplication.wait(for: .runningForeground)
    await server.appendRoute("POST /app/launched") { request in
      let body: Data
      do { body = try await request.bodyData }
      catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
      guard
        let root = try? JSONSerialization.jsonObject(with: body) as? [String: Any],
        let bundleId = root["bundleId"] as? String, !bundleId.isEmpty
      else {
        return SessionRoute.badRequest(reason: "expected {\"bundleId\": \"<id>\"}")
      }
      if let cache = Self.currentAppAliveCache {
        await cache.markAlive(bundleId: bundleId)
      }
      let seen = await Self.currentAppRunningWaiter?(bundleId, 5) ?? "not-asked"
      return HTTPResponse(
        statusCode: .ok, headers: [.contentType: "application/json"],
        body: Data(#"{"ok":true,"seen":"\#(seen)"}"#.utf8))
    }

    // OK MEANS: bookkeeping — a session record was opened; the app it names is activated by the steps that follow, not by this.
    // LONGEST WAIT /session/open: 30000 ms — XCUIApplication.activate() when asked to
    await server.appendRoute("POST /session/open") { request in
      let body: Data
      do { body = try await request.bodyData }
      catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
      let req: SessionRoute.OpenRequest
      do { req = try SessionRoute.decodeOpen(body) }
      catch {
        return SessionRoute.badRequest(reason: "\(error)")
      }
      return await Self.guardedResponse(
        fallback: SessionRoute.badRequest(reason: "handler crashed")
      ) {
        let outcome = await handlers.open(req)
        // A successful open re-establishes the target for
        // this bundle; clear any suppression entry.
        if let cache = Self.currentAppAliveCache {
          await cache.markAlive(bundleId: req.bundleId)
        }
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        return SessionRoute.openResponse(
          SessionRoute.OpenResponse(
            sessionId: outcome.sessionId,
            activatedOnce: outcome.activatedOnce,
            serverTimeMs: now
          )
        )
      }
    }
    // OK MEANS: bookkeeping — the session this names is no longer held here.
    // LONGEST WAIT /session/close: 0 ms
    await server.appendRoute("POST /session/close") { request in
      let body: Data
      do { body = try await request.bodyData }
      catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
      let req: SessionRoute.CloseRequest
      do { req = try SessionRoute.decodeClose(body) }
      catch {
        return SessionRoute.badRequest(reason: "\(error)")
      }
      return await Self.guardedResponse(
        fallback: SessionRoute.closeResponse(ok: false)
      ) {
        let outcome = await handlers.close(req)
        return SessionRoute.closeResponse(ok: outcome.ok)
      }
    }
    // OK MEANS: outcome — the app was asked to come forward again and answered that it is.
    // LONGEST WAIT /session/renew-activation: 30000 ms — XCUIApplication.activate()
    await server.appendRoute("POST /session/renew-activation") { request in
      let body: Data
      do { body = try await request.bodyData }
      catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
      let req: SessionRoute.RenewRequest
      do { req = try SessionRoute.decodeRenew(body) }
      catch {
        return SessionRoute.badRequest(reason: "\(error)")
      }
      return await Self.guardedResponse(
        fallback: SessionRoute.renewResponse(ok: false, activated: false)
      ) {
        let outcome = await handlers.renew(req)
        if outcome.notFound {
          return SessionRoute.notFound(reason: "unknown session id")
        }
        return SessionRoute.renewResponse(ok: outcome.ok, activated: outcome.activated)
      }
    }
    // POST /session/close-all
    // OK MEANS: bookkeeping — every session this runner held is released.
    // LONGEST WAIT /session/close-all: 0 ms
    await server.appendRoute("POST /session/close-all") { _ in
      return await Self.guardedResponse(
        fallback: SessionRoute.closeAllResponse(closed: 0)
      ) {
        let outcome = await handlers.closeAll()
        return SessionRoute.closeAllResponse(closed: outcome.closed)
      }
    }
    // POST /session/list
    // OK MEANS: reading — what sessions this runner holds; it acts on nothing.
    // LONGEST WAIT /session/list: 0 ms
    await server.appendRoute("POST /session/list") { _ in
      return await Self.guardedResponse(
        fallback: SessionRoute.listResponse([])
      ) {
        let outcome = await handlers.list()
        return SessionRoute.listResponse(outcome.sessions)
      }
    }
    // POST /diagnostic/dump
    // OK MEANS: reading — what the runner can say about itself right now.
    // LONGEST WAIT /diagnostic/dump: 0 ms
    await server.appendRoute("POST /diagnostic/dump") { _ in
      return await Self.guardedResponse(
        fallback: SessionRoute.diagnosticResponse(
          SessionRoute.DiagnosticSnapshot(
            sessions: [], simHealth: "unknown", supervisorPid: nil, uptimeMs: 0
          )
        )
      ) {
        let outcome = await handlers.diagnostic()
        return SessionRoute.diagnosticResponse(outcome.snapshot)
      }
    }
    await registerAppLifecycleRoutes(server: server, handlers: handlers)
  }

  private static func registerAppLifecycleRoutes(server: HTTPServer, handlers: SessionHandlers) async {
    // POST /session/terminate-app + /session/launch-app
    // LONGEST WAIT /session/terminate-app: 30000 ms — XCUIApplication.terminate()
    // LONGEST WAIT /session/launch-app: 30000 ms — XCUIApplication.launch()
    for (path, isTerminate) in [("POST /session/terminate-app", true), ("POST /session/launch-app", false)] {
      let isTerm = isTerminate
      await server.appendRoute(HTTPRoute(path)) { request in
        let body: Data
        do { body = try await request.bodyData }
        catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
        let req: SessionRoute.AppLifecycleRequest
        do { req = try SessionRoute.decodeAppLifecycle(body) }
        catch {
          return SessionRoute.badRequest(reason: "\(error)")
        }
        return await Self.guardedResponse(
          fallback: SessionRoute.appLifecycleResponse(ok: false, wallMs: 0)
        ) {
          let outcome = isTerm
            ? await handlers.terminateApp(req)
            : await handlers.launchApp(req)
          if outcome.notFound {
            return SessionRoute.notFound(reason: "unknown session id")
          }
          return SessionRoute.appLifecycleResponse(
            ok: outcome.ok,
            wallMs: outcome.wallMs,
            waitedMs: outcome.waitedMs,
            terminalState: outcome.terminalState,
            terminatedCooperatively: outcome.terminatedCooperatively,
            reachedInteractive: outcome.reachedInteractive,
            interactiveNamedIds: outcome.interactiveNamedIds
          )
        }
      }
    }
    // POST /session/relaunch-app
    // OK MEANS: outcome — the app was terminated and launched again, and the launch answered.
    // LONGEST WAIT /session/relaunch-app: 60000 ms — XCUIApplication.terminate() then launch()
    await server.appendRoute("POST /session/relaunch-app") { request in
      let body: Data
      do { body = try await request.bodyData }
      catch { return SessionRoute.badRequest(reason: "failed to read body: \(error)") }
      let req: SessionRoute.RelaunchRequest
      do { req = try SessionRoute.decodeRelaunch(body) }
      catch {
        return SessionRoute.badRequest(reason: "\(error)")
      }
      return await Self.guardedResponse(
        fallback: SessionRoute.relaunchResponse(ok: false, wallMs: 0)
      ) {
        let outcome = await handlers.relaunchApp(req)
        if outcome.notFound {
          return SessionRoute.notFound(reason: "unknown session id")
        }
        // A successful relaunch clears any suppression
        // for the target bundle.
        if outcome.ok,
           let cache = Self.currentAppAliveCache,
           let bundleId = Self.currentContext.bundleId {
          await cache.markAlive(bundleId: bundleId)
        }
        return SessionRoute.relaunchResponse(ok: outcome.ok, wallMs: outcome.wallMs)
      }
    }
  }
}

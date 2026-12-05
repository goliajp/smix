import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerSystemPopupsRoutes(
    server: HTTPServer,
    systemPopupsHandler: SystemPopupsHandler?,
    systemPopupActionHandler: SystemPopupActionHandler?
  ) async {
    // `GET /system-popups[?include=]`. Core-flat popup sense; the SDK
    // runner-client posts without a query for the default nil scope;
    // `?include=all-windows` reaches the handler verbatim (same
    // mechanism as /tree). Sense failure ⇒ guard returns
    // the empty-popups envelope (NOT 5xx) so the upper layer reads
    // "nothing observed right now" rather than a protocol error.
    if let systemPopupsHandler {
      // LONGEST WAIT /system-popups: 11000 ms — the system-popup walk stops at its 11 s budget
      await server.appendRoute("GET /system-popups") { request in
        return await Self.contextGuardedResponse(request: request,
          fallback: SystemPopupsRoute.success(popups: [])
        ) {
          // Per-session 500 ms floor. sessionKey defaults
          // to the RequestContext session id when present; otherwise
          // "default" (a single bucket for header-less callers).
          if let pacer = Self.currentPopupPacer {
            let sessionKey = Self.currentContext.sessionId ?? "default"
            if let remainMs = await pacer.tryTake(sessionKey: sessionKey) {
              return SystemPopupsRoute.tooManyRequests(retryAfterMs: remainMs)
            }
          }
          // App-alive suppression short-circuit. When
          // the bundle is known-dead, return empty popups without
          // running any XCUIQuery.
          if let cache = Self.currentAppAliveCache,
             let bundleId = Self.currentContext.bundleId,
             await cache.isSuppressed(bundleId: bundleId) {
            return SystemPopupsRoute.success(popups: [])
          }
          let popups = await systemPopupsHandler(request.query["include"])
          return SystemPopupsRoute.success(popups: popups)
        }
      }
    }

    // POST /system-popup-action. Decodes Request {popupId,
    // buttonId}, dispatches to systemPopupActionHandler. .found ⇒ 200
    // ok envelope; .notFound (popup or button id missed at the UITest
    // side) ⇒ 404 not_found envelope echoing the input ids so the caller
    // can correlate against its prior enumerate. Guarded so a
    // vanished-element NSException inside the handler (the same
    // XCUITest hazard /tap and /scroll already protect against)
    // surfaces as `not_found` instead of escaping the closure. No
    // `?include=` — the action route is element-level but id-keyed; the
    // include scope was decided at enumerate time on the sense path.
    if let systemPopupActionHandler {
      // OK MEANS: injected — the popup's button was tapped, or the popup was no longer there to tap.
      // LONGEST WAIT /system-popup-action: 0 ms — its touch waits for the daemon with no bound; the host ends it
      await server.appendRoute("POST /system-popup-action") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return SystemPopupActionRoute.badRequest(
            reason: "failed to read body: \(error)")
        }
        let req: SystemPopupActionRoute.Request
        do {
          req = try SystemPopupActionRoute.decode(body)
        } catch let e as SystemPopupActionRoute.DecodeError {
          return SystemPopupActionRoute.badRequest(reason: "\(e)")
        } catch {
          return SystemPopupActionRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: SystemPopupActionRoute.notFound(
            popupId: req.popupId, buttonId: req.buttonId)
        ) {
          let outcome = await systemPopupActionHandler(req.popupId, req.buttonId)
          switch outcome {
          case .found:
            return SystemPopupActionRoute.success()
          case .notFound:
            return SystemPopupActionRoute.notFound(
              popupId: req.popupId, buttonId: req.buttonId)
          }
        }
      }
    }

  }
}

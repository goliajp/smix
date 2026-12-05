import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerNavigationRoutes(
    server: HTTPServer,
    foregroundHandler: ForegroundHandler?,
    backHandler: BackHandler?,
    swipeOnceHandler: SwipeOnceHandler?
  ) async {
    // POST /foreground. Decodes ForegroundRequest, calls
    // foregroundHandler with bundleId, wraps result in {ok:<bool>} envelope.
    // Guarded so an XCUITest NSException inside the handler (the
    // XCUIApplication.activate same mid-interaction hazard /tap and /scroll
    // already protect against) surfaces as `ok:false` instead of escaping
    // the closure into FlyingFox's withThrowingTaskGroup. No `?include=`
    // query — foreground is an app-level act, not element-level (no scope).
    if let foregroundHandler {
      // OK MEANS: outcome — the app was asked to come forward and XCUITest did not refuse the request.
      // LONGEST WAIT /foreground: 30000 ms — XCUIApplication.activate()
      await server.appendRoute("POST /foreground") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return ForegroundRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: ForegroundRoute.ForegroundRequest
        do {
          req = try ForegroundRoute.decode(body)
        } catch let e as ForegroundRoute.DecodeError {
          return ForegroundRoute.badRequest(reason: "\(e)")
        } catch {
          return ForegroundRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: ForegroundRoute.success(ok: false)
        ) {
          let ok = await foregroundHandler(req.bundleId)
          return ForegroundRoute.success(ok: ok)
        }
      }
    }

    // POST /back. Decodes BackRequest (empty body OK), calls
    // backHandler, wraps result in {ok:<bool>} envelope. Guarded so an
    // XCUITest NSException inside the handler (the navigationBars query +
    // .tap() mid-interaction hazard that /tap and /scroll already protect
    // against) surfaces as `ok:false` instead of escaping the closure.
    // No `?include=` query — back is app-level navigation, not element-level.
    if let backHandler {
      // OK MEANS: outcome — the screen was observed to change after the gesture, not merely that a gesture went out.
      // LONGEST WAIT /back: 20500 ms — five 2 s navigation settles, two 5 s synthesis waits, one 0.5 s settle
      await server.appendRoute("POST /back") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return BackRoute.badRequest(reason: "failed to read body: \(error)")
        }
        do {
          _ = try BackRoute.decode(body)
        } catch let e as BackRoute.DecodeError {
          return BackRoute.badRequest(reason: "\(e)")
        } catch {
          return BackRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: BackRoute.success(ok: false)
        ) {
          let outcome = await backHandler()
          return BackRoute.success(
            ok: outcome.ok,
            settledBy: outcome.settledBy,
            saw: outcome.saw
          )
        }
      }
    }

    // POST /swipe-once. Single-swipe gesture, no probe, no
    // selector. Used by driver-side host-loop scrollUntilVisible to bypass
    // runner-side XCUIElement query.firstMatch stall on dict-only RN elements
    // (which triggers FlyingFox 15s handler timeout → /scroll 500). `?include=`
    // query optional (forwarded as scope param, currently only ignored — swipe
    // is app-level gesture).
    if let swipeOnceHandler {
      // OK MEANS: injected — one swipe was dispatched.
      // LONGEST WAIT /swipe-once: 0 ms
      await server.appendRoute("POST /swipe-once") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return SwipeOnceRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: SwipeOnceRoute.SwipeOnceRequest
        do {
          req = try SwipeOnceRoute.decode(body)
        } catch let e as SwipeOnceRoute.DecodeError {
          return SwipeOnceRoute.badRequest(reason: "\(e)")
        } catch {
          return SwipeOnceRoute.badRequest(reason: "\(error)")
        }
        let scope = request.query["include"]
        return await Self.contextGuardedResponse(request: request,
          fallback: SwipeOnceRoute.success(ok: false)
        ) {
          let ok = await swipeOnceHandler(req.direction.rawValue, scope)
          return SwipeOnceRoute.success(ok: ok)
        }
      }
    }

  }
}

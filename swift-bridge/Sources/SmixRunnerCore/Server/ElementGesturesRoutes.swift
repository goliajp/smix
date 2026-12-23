import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerElementGesturesRoutes(
    server: HTTPServer,
    tapAtCoordHandler: TapAtCoordHandler?,
    hittableHandler: HittableHandler?,
    tapByIdHandler: TapByIdHandler?
  ) async {
    // POST /tap-at-norm-coord. Coord-based tap via
    // `app.coordinate(withNormalizedOffset:).tap()`. Body `{"nx", "ny"}` ∈ [0,1].
    // Pairs a host-side DFS-first resolve with the runner's native UI
    // event chain.
    if let tapAtCoordHandler {
      // OK MEANS: injected — the touch was dispatched at that point of the frame.
      // LONGEST WAIT /tap-at-norm-coord: from the request — times × interval and each touch
      await server.appendRoute("POST /tap-at-norm-coord") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return TapAtCoordRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: TapAtCoordRoute.TapAtCoordRequest
        do {
          req = try TapAtCoordRoute.decode(body)
        } catch let e as TapAtCoordRoute.DecodeError {
          return TapAtCoordRoute.badRequest(reason: "\(e)")
        } catch {
          return TapAtCoordRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: TapAtCoordRoute.success(ok: false)
        ) {
          let outcome = await tapAtCoordHandler(
            req.nx, req.ny, req.times, req.intervalMs, req.holdMs, req.doubleTap, req.aimedAt)
          switch outcome.refused {
          case .gone(let saw)?: return TapAtCoordRoute.targetGone(saw: saw)
          case .moved(let saw)?: return TapAtCoordRoute.targetMoved(saw: saw)
          case .spaces(let json)?: return TapAtCoordRoute.spacesDisagree(json: json)
          case nil: break
          }
          return TapAtCoordRoute.success(
            ok: outcome.ok, chain: outcome.chain, press: outcome.press)
        }
      }
    }

    // POST /tap-by-id {"id":"<a11y-id>"}. XCUIElement.tap() via
    // the XCTest gesture-recognizer chain for SwiftUI .sheet/.alert/
    // .confirmationDialog/.fullScreenCover dismiss buttons that the default
    // host-HID-at-coord path can't trigger. Parallel to /tap-at-norm-coord;
    // /tap itself is left untouched.
    if let hittableHandler {
      // OK MEANS: reading — XCUITest said whether a touch at the element would reach it; nothing was touched.
      // LONGEST WAIT /hittable: 0 ms — one live query, no wait of its own
      await server.appendRoute("POST /hittable") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return TapByIdRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let id: String
        do {
          id = try TapByIdRoute.decodeId(body)
        } catch {
          return TapByIdRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: HittableRoute.response(
            .unknown(why: "the request context was lost before the element was looked at"))
        ) {
          HittableRoute.response(await hittableHandler(id))
        }
      }
    }

    if let tapByIdHandler {
      // OK MEANS: injected — the touch was dispatched at the element with that identifier, or there was no such element.
      // LONGEST WAIT /tap-by-id: from the request — lookBoundMs (5 s when absent: 2 s for a button, 3 s for anything else), then with a bound at most PastBound.pastBoundMs before the press, and the press
      await server.appendRoute("POST /tap-by-id") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return TapByIdRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: TapByIdRoute.TapByIdRequest
        do {
          req = try TapByIdRoute.decode(body)
        } catch let e as TapByIdRoute.DecodeError {
          return TapByIdRoute.badRequest(reason: "\(e)")
        } catch {
          return TapByIdRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: TapByIdRoute.response(.init(ok: false))
        ) {
          TapByIdRoute.response(await tapByIdHandler(req.id, req.lookBoundMs))
        }
      }
    }

  }
}

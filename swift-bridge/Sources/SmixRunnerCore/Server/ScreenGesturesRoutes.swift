import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerScreenGesturesRoutes(
    server: HTTPServer,
    findTextByOcrHandler: FindTextByOcrHandler?,
    screenshotHandler: ScreenshotHandler?,
    swipeAtCoordHandler: SwipeAtCoordHandler?,
    swipeOnceHandler: SwipeOnceHandler?,
    pinchHandler: PinchHandler?,
    dragHandler: DragHandler?
  ) async {
    // POST /find-text-by-ocr. Apple Vision OCR over current
    // XCUIScreen screenshot. L5 sense layer per a11y-i18n master plan.
    if let findTextByOcrHandler {
      // OK MEANS: reading — whether the text was found in the pixels; nothing is touched.
      // LONGEST WAIT /find-text-by-ocr: 0 ms
      await server.appendRoute("POST /find-text-by-ocr") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return FindTextByOcrRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: FindTextByOcrRoute.FindTextByOcrRequest
        do {
          req = try FindTextByOcrRoute.decode(body)
        } catch let e as FindTextByOcrRoute.DecodeError {
          return FindTextByOcrRoute.badRequest(reason: "\(e)")
        } catch {
          return FindTextByOcrRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: FindTextByOcrRoute.success(found: false, frame: nil)
        ) {
          if let why = FindTextByOcrRoute.unavailableHere { return FindTextByOcrRoute.unavailable(why) }
          let frame = await findTextByOcrHandler(req.text, req.locales, req.recognitionLevel)
          return FindTextByOcrRoute.success(found: frame != nil, frame: frame)
        }
      }
    }

    // GET /screenshot. PNG of the whole screen via XCUIScreen.
    //
    // The only way to see a physical device: `simctl io screenshot`
    // covers simulators and Apple exposes no equivalent for a phone
    // through `devicectl`, so before this route a real iPhone could be
    // tapped and read but never photographed.
    //
    // Bare `guardedResponse`, not the context-guarded one: this
    // photographs the screen, not the target app, so there is no bundle
    // to rebind to — the same reason /press-key and /set-orientation
    // skip it.
    if let screenshotHandler {
      // LONGEST WAIT /screenshot: 0 ms
      await server.appendRoute("GET /screenshot") { _ in
        await Self.guardedResponse(
          fallback: ScreenshotRoute.response(
            png: nil,
            reason: "the screenshot attempt raised an XCTest issue"
          )
        ) {
          ScreenshotRoute.response(
            png: await screenshotHandler(),
            reason: "XCUIScreen returned no PNG representation"
          )
        }
      }
    }

    // POST /swipe-at-norm-coord. From-to coordinate swipe gesture
    // via Apple native event chain (XCSynthesizedEventRecord +
    // XCPointerEventPath moveToPoint / liftUp). Body
    // `{"fromNx","fromNy","toNx","toNy"}` ∈ [0,1]. Normalized-coordinate
    // escape-hatch companion to /tap-at-norm-coord.
    if let swipeAtCoordHandler {
      // An Apple TV refuses by name before anything is dispatched.
      // OK MEANS: injected — the swipe was dispatched between those two points.
      // LONGEST WAIT /swipe-at-norm-coord: 0 ms
      await server.appendRoute("POST /swipe-at-norm-coord") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return SwipeAtCoordRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: SwipeAtCoordRoute.SwipeAtCoordRequest
        do {
          req = try SwipeAtCoordRoute.decode(body)
        } catch let e as SwipeAtCoordRoute.DecodeError {
          return SwipeAtCoordRoute.badRequest(reason: "\(e)")
        } catch {
          return SwipeAtCoordRoute.badRequest(reason: "\(error)")
        }
        if let saw = SwipeAtCoordRoute.noTouchScreen {
          return SwipeAtCoordRoute.unsupported(saw: saw)
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: SwipeAtCoordRoute.success(ok: false)
        ) {
          let ok = await swipeAtCoordHandler(req.fromNx, req.fromNy, req.toNx, req.toNy)
          return SwipeAtCoordRoute.success(ok: ok)
        }
      }
    }

    // POST /scroll-screen. One step of a bare scroll, through the handlers
    // of the two routes it is made of: the finger path goes to the swipe
    // handler, and on an Apple TV the direction goes to the one that
    // presses the remote's arrow.
    if let swipeAtCoordHandler, let swipeOnceHandler {
      // OK MEANS: injected — the finger path was dispatched as /swipe-at-norm-coord dispatches it; on an Apple TV, the remote's arrow toward `direction` was pressed.
      // LONGEST WAIT /scroll-screen: 0 ms
      await server.appendRoute("POST /scroll-screen") { request in
        let req: ScrollScreenRoute.ScrollScreenRequest
        do {
          req = try ScrollScreenRoute.decode(try await request.bodyData)
        } catch {
          return SwipeAtCoordRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: SwipeAtCoordRoute.success(ok: false)
        ) {
          let ok: Bool
          switch ScrollScreenRoute.act(req, noTouchScreen: SwipeAtCoordRoute.noTouchScreen != nil) {
          case .swipe(let p): ok = await swipeAtCoordHandler(p.fromNx, p.fromNy, p.toNx, p.toNy)
          case .remoteArrow(let direction): ok = await swipeOnceHandler(direction.rawValue, nil)
          }
          return SwipeAtCoordRoute.success(ok: ok)
        }
      }
    }

    if let pinchHandler {
      // OK MEANS: injected — both fingers' touches were dispatched along the planned paths; whether the app zoomed is the caller's next assertion.
      // LONGEST WAIT /pinch-at-norm-coord: from the request — durationMs + panMs and 0.4 s around them (prerollMs, holdBeforeLiftMs)
      await server.appendRoute("POST /pinch-at-norm-coord") { request in
        let req: PinchRoute.PinchRequest
        do {
          req = try PinchRoute.decode(try await request.bodyData)
        } catch {
          return PinchRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request, fallback: PinchRoute.failure()) {
          PinchRoute.response(for: await pinchHandler(req))
        }
      }
    }

    if let dragHandler {
      // OK MEANS: injected — the press, the move and the rest were dispatched as one touch; whether anything moved is the caller's next assertion.
      // LONGEST WAIT /drag-at-norm-coord: from the request — holdMs + durationMs + releaseMs
      await server.appendRoute("POST /drag-at-norm-coord") { request in
        let req: DragRoute.DragRequest
        do {
          req = try DragRoute.decode(try await request.bodyData)
        } catch {
          return DragRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request, fallback: DragRoute.success(ok: false)) {
          await DragRoute.answer(req, noTouchScreen: DragRoute.noTouchScreen, send: dragHandler)
        }
      }
    }

  }
}

import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerDeviceActionsRoutes(
    server: HTTPServer,
    hideKeyboardHandler: HideKeyboardHandler?,
    inputTextHandler: InputTextHandler?,
    setOrientationHandler: SetOrientationHandler?,
    crownHandler: CrownHandler?
  ) async {
    // POST /set-orientation. XCUIDevice.shared.orientation public
    // XCUI API. Body {orientation: "portrait|portraitUpsideDown|landscapeLeft|landscapeRight"}.
    if let setOrientationHandler {
      // OK MEANS: outcome — the device reported the orientation asked for, the value this route just set; the app's layout is not read.
      // LONGEST WAIT /set-orientation: 3000 ms — reads of the device's orientation until it is the one asked for
      await server.appendRoute("POST /set-orientation") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return SetOrientationRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: SetOrientationRoute.SetOrientationRequest
        do {
          req = try SetOrientationRoute.decode(body)
        } catch let e as SetOrientationRoute.DecodeError {
          return SetOrientationRoute.badRequest(reason: "\(e)")
        } catch {
          return SetOrientationRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: SetOrientationRoute.success(ok: false)
        ) {
          guard let outcome = await setOrientationHandler(req.orientation) else {
            return SetOrientationRoute.success(ok: false)
          }
          return SetOrientationRoute.success(outcome)
        }
      }
    }

    if let crownHandler {
      // OK MEANS: injected — the turn was handed to XCTest; what it scrolled is not read back.
      // LONGEST WAIT /rotate-crown: from the request — rotations ÷ velocity
      await server.appendRoute("POST /rotate-crown") { request in
        let req: CrownRoute.Request
        do {
          req = try CrownRoute.decode(try await request.bodyData)
        } catch {
          return CrownRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: CrownRoute.response(.raised)
        ) {
          CrownRoute.response(await crownHandler(req))
        }
      }
    }

    // POST /hide-keyboard. Decodes HideKeyboardRequest (empty
    // body OK; mirrors /back), calls hideKeyboardHandler, wraps result in
    // {ok:<bool>} envelope. Guarded so an XCUITest NSException inside the
    // handler (keyboards.firstMatch.swipeDown() mid-interaction hazard that
    // /tap / /back already protect against) surfaces as `ok:false` instead
    // of escaping the closure. No `?include=` query — keyboard dismiss is
    // app-level, not element-level.
    if let hideKeyboardHandler {
      // OK MEANS: outcome — the keyboard was observed to leave, not merely that a dismissal was sent.
      // LONGEST WAIT /hide-keyboard: from the request — budgetMs
      await server.appendRoute("POST /hide-keyboard") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return HideKeyboardRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: HideKeyboardRoute.HideKeyboardRequest
        do {
          req = try HideKeyboardRoute.decode(body)
        } catch let e as HideKeyboardRoute.DecodeError {
          return HideKeyboardRoute.badRequest(reason: "\(e)")
        } catch {
          return HideKeyboardRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: HideKeyboardRoute.outcome(
            .couldNotTell(why: "the request context was lost before the keyboard was looked at"))
        ) {
          let deadline = req.budgetMs.map { Date().addingTimeInterval(Double($0) / 1000) }
          return HideKeyboardRoute.outcome(await hideKeyboardHandler(deadline))
        }
      }
    }

    // POST /input-text. Decodes InputTextRequest ({"text": <string>},
    // same body the Kotlin runner accepts), with `Input-Dispatch-Mode` read
    // as /fill reads it, calls inputTextHandler, and answers what the field
    // read. Guarded so an NSException inside the handler surfaces as
    // `ok:false` instead of escaping the closure. No `?include=` query —
    // typing targets the focused element, not a selector-resolved one.
    if let inputTextHandler {
      // OK MEANS: outcome — the text was typed and the field read back.
      // LONGEST WAIT /input-text: from the request — focusBoundMs, the text's length, then readBoundMs
      await server.appendRoute("POST /input-text") { request in
        let body: Data
        do {
          body = try await request.bodyData
        } catch {
          return InputTextRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let rawDispatch = request.headers[HTTPHeader("Input-Dispatch-Mode")]
        guard let dispatch = InputDispatchMode.parse(rawDispatch) else {
          return InputTextRoute.badRequest(reason: InputDispatchMode.unknown(rawDispatch ?? ""))
        }
        let req: InputTextRoute.InputTextRequest
        do {
          req = try InputTextRoute.decode(body, keyEvents: dispatch == .keyEvents)
        } catch let e as InputTextRoute.DecodeError {
          return InputTextRoute.badRequest(reason: e.reason)
        } catch {
          return InputTextRoute.badRequest(reason: "\(error)")
        }
        return await Self.contextGuardedResponse(request: request,
          fallback: InputTextRoute.success(ok: false)
        ) {
          return InputTextRoute.answer(await inputTextHandler(req))
        }
      }
    }

  }
}

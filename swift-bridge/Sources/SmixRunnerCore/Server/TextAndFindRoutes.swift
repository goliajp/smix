import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerTextAndFindRoutes(
    server: HTTPServer,
    fillHandler: FillHandler?,
    clearHandler: ClearHandler?,
    pressKeyHandler: PressKeyHandler?,
    findHandler: FindHandler?,
    keyboardStateHandler: KeyboardStateHandler?
  ) async {
    // Keyboard ops are only registered when handlers are provided, so
    // UITest targets without fill support stay binary compatible.
    //
    // The wire shape supports embedding the post-action AX tree snapshot
    // in the same response (saving the SDK one HTTP round-trip when an
    // `expect` follows a fill/clear/pressKey), but on the iOS 26 sim
    // `XCUIApplication.snapshot()` costs 80-150 ms per call — heavier
    // than the /tree round-trip it saves. Measured over a 30-step flow
    // with 7 fills, enabling snapshot-in-response REGRESSED per-step
    // timing from 441 ms to 487 ms (+10%). The capability is kept in the
    // wire (`KeyboardRoute.successWithTree` + the `tree` response field)
    // and in the SDK-side cache (`SimctlDriver.cacheTreeIfPresent` +
    // `cachedTree` TTL) so it can be re-enabled if snapshot cost drops
    // (e.g. a shallower snapshot or a batched event sequence).
    // Current behaviour: emit stages only, never a tree.
    @Sendable func successFor(_ outcome: KeyboardOutcome, _ route: FillSequence.Route)
      -> HTTPResponse?
    {
      switch outcome {
      case .success(let focusMs, let daemonSendMs):
        return KeyboardRoute.successWithStages(focusMs: focusMs, daemonSendMs: daemonSendMs)
      case .answered(let answer, let focusMs, let daemonSendMs):
        return FillSequence.body(answer, route: route, stages: (focusMs, daemonSendMs))
          .map(FillSequence.response)
      case .notFound, .nothingFocused, .fieldNotRead:
        return nil
      }
    }

    if let fillHandler {
      // OK MEANS: outcome — the field was typed into and read back.
      // LONGEST WAIT /fill: from the request — every key at typingFrequency after one automation stall, the wait for focus and focusBoundMs (2000 ms for a named field and no tapped), a clear's two runs of delete keys and clearBoundMs, then readBoundMs
      await server.appendRoute("POST /fill") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return KeyboardRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let rawDispatch = request.headers[HTTPHeader("Input-Dispatch-Mode")]
        guard let dispatch = InputDispatchMode.parse(rawDispatch) else {
          return KeyboardRoute.badRequest(reason: InputDispatchMode.unknown(rawDispatch ?? ""))
        }
        let req: KeyboardRoute.FillRequest
        do { req = try KeyboardRoute.decodeFill(body, keyEvents: dispatch == .keyEvents) }
        catch let e as KeyboardRoute.DecodeError { return KeyboardRoute.badRequest(reason: e.reason) }
        catch { return KeyboardRoute.badRequest(reason: "\(error)") }
        // Same reason as /find: typing is done to the target app, and
        // without the wrapper a cross-app fill typed into whichever app
        // the runner booted with.
        return await Self.contextGuardedResponse(
          request: request,
          fallback: KeyboardRoute.notFound(selector: req.selector)
        ) {
          let outcome = await fillHandler(req, request.query["include"], dispatch)
          if case let .nothingFocused(saw) = outcome {
            return KeyboardRoute.notFound(selector: req.selector, saw: saw)
          }
          if case let .fieldNotRead(saw) = outcome {
            return KeyboardRoute.fieldNotRead(selector: req.selector, saw: saw)
          }
          return successFor(outcome, .fill) ?? KeyboardRoute.notFound(selector: req.selector)
        }
      }
    }
    if let clearHandler {
      // OK MEANS: outcome — the field was emptied and read back.
      // LONGEST WAIT /clear: from the request — focusBoundMs (2000 ms for a named field and no tapped), two runs of delete keys and clearBoundMs
      await server.appendRoute("POST /clear") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return KeyboardRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let rawDispatch = request.headers[HTTPHeader("Input-Dispatch-Mode")]
        guard let dispatch = InputDispatchMode.parse(rawDispatch) else {
          return KeyboardRoute.badRequest(reason: InputDispatchMode.unknown(rawDispatch ?? ""))
        }
        let req: KeyboardRoute.ClearRequest
        do { req = try KeyboardRoute.decodeClear(body, keyEvents: dispatch == .keyEvents) }
        catch let e as KeyboardRoute.DecodeError { return KeyboardRoute.badRequest(reason: e.reason) }
        catch { return KeyboardRoute.badRequest(reason: "\(error)") }
        // Same reason as /find and /fill.
        return await Self.contextGuardedResponse(
          request: request,
          fallback: KeyboardRoute.notFound(selector: req.selector)
        ) {
          let outcome = await clearHandler(req, request.query["include"])
          if case let .fieldNotRead(saw) = outcome {
            return KeyboardRoute.fieldNotRead(selector: req.selector, saw: saw)
          }
          return successFor(outcome, .clear) ?? KeyboardRoute.notFound(selector: req.selector)
        }
      }
    }
    if let pressKeyHandler {
      // OK MEANS: injected — the key event was dispatched.
      // LONGEST WAIT /press-key: 0 ms
      await server.appendRoute("POST /press-key") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return KeyboardRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: KeyboardRoute.PressKeyRequest
        do { req = try KeyboardRoute.decodePressKey(body) }
        catch let e as KeyboardRoute.DecodeError { return KeyboardRoute.badRequest(reason: "\(e)") }
        catch { return KeyboardRoute.badRequest(reason: "\(error)") }
        if let why = KeyboardRoute.missingButton(
          key: req.key, onSimulator: KeyboardRoute.runsOnSimulator)
        {
          return KeyboardRoute.noSuchButton(saw: why)
        }
        let outcome = await pressKeyHandler(req.key)
        return successFor(outcome, .fill) ?? KeyboardRoute.unsupportedKey(key: req.key)
      }
    }

    // /find lets the SDK side ask "does this selector match" without
    // the cost of /tree (full snapshot serialization + JS predicate walk).
    if let findHandler {
      // OK MEANS: reading — whether the selector matched; nothing is touched.
      // LONGEST WAIT /find: 0 ms
      await server.appendRoute("POST /find") { request in
        let body: Data
        do { body = try await request.bodyData } catch {
          return FindRoute.badRequest(reason: "failed to read body: \(error)")
        }
        let req: FindRoute.FindRequest
        do { req = try FindRoute.decode(body) }
        catch let e as FindRoute.DecodeError { return FindRoute.badRequest(reason: "\(e)") }
        catch { return FindRoute.badRequest(reason: "\(error)") }
        // Same `?include=` mechanism as GET /tree. nil ⇒ the default
        // `app.descendants(.any)` query (the SDK posts /find with no
        // query).
        // Wrapped, because this route operates on the target app and
        // the `App-Bundle-Id` header is how a request says which one.
        // It was not, so `currentContext` stayed at its default,
        // `resolveApp()` always returned the app the runner booted
        // with, and every cross-app request silently queried the wrong
        // process — `/tree` honoured the header and this did not, so a
        // flow could see an element in the tree and fail to find it.
        return await Self.contextGuardedResponse(
          request: request,
          fallback: FindRoute.success(found: false)
        ) {
          let outcome = await findHandler(
            req.selector.text, request.query["include"], req.requireOnScreen)
          return FindRoute.success(found: outcome.found, diagnostics: outcome.diagnostics)
        }
      }
    }

    // registered only where the UITest target supplies a reader: iPhone and iPad
    if let keyboardStateHandler {
      // OK MEANS: reading — whether a hardware keyboard is connected and, unless `?focused=skip`, what holds the focus; nothing is touched.
      // LONGEST WAIT /keyboard-state: 0 ms
      await server.appendRoute("GET /keyboard-state") { request in
        // the focused element is the target app's, so the request says which app
        return await Self.contextGuardedResponse(
          request: request,
          fallback: KeyboardStateRoute.unreadable(
            "the request context was lost before the keyboard was read")
        ) {
          let reading = await keyboardStateHandler(
            KeyboardStateRoute.readsFocus(query: request.query["focused"]))
          return KeyboardStateRoute.response(
            reading, onSimulator: KeyboardRoute.runsOnSimulator,
            udid: ProcessInfo.processInfo.environment["SIMULATOR_UDID"])
        }
      }
    }
  }
}

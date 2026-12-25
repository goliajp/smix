import FlyingFox
import Foundation

extension SmixRunnerServer {
  func registerTapAndTreeRoutes(
    server: HTTPServer,
    tapHandler: @escaping TapHandler,
    snapshotHandler: @escaping SnapshotHandler
  ) async {
    // OK MEANS: injected — the touch was dispatched at the element that matched; whether the app reacted is the caller's next assertion.
    // LONGEST WAIT /tap: from the request — lookBoundMs (3 s when absent); the daemon touch has no bound, the host ends it
    await server.appendRoute("POST /tap") { request in
      let body: Data
      do {
        body = try await request.bodyData
      } catch {
        return TapRoute.badRequest(reason: "failed to read body: \(error)")
      }
      let req: TapRoute.TapRequest
      do {
        req = try TapRoute.decode(body)
      } catch let e as TapRoute.DecodeError {
        return TapRoute.badRequest(reason: "\(e)")
      } catch {
        return TapRoute.badRequest(reason: "\(error)")
      }
      // The handler drives XCUITest; if a resolved element vanishes
      // mid-tap the ObjC trampoline surfaces a thrown error. Convert it
      // to the route's own notFound envelope instead of letting it
      // escape the closure and kill the runner.
      //
      // Same `?include=` mechanism as GET /tree
      // (`request.query["include"]`, FlyingFox `[QueryItem]` string
      // subscript, method-independent). nil ⇒ the default element
      // source (the SDK posts no query).
      let scope = request.query["include"]
      return await Self.contextGuardedResponse(request: request,
        fallback: TapRoute.notFound(selector: req.selector)
      ) {
        let outcome = await tapHandler(req, scope)
        switch outcome {
        case .matched(let label, let stages, let frame, let appFrame):
          return TapRoute.success(
            matchedLabel: label,
            stages: stages,
            frame: frame,
            appFrame: appFrame
          )
        case .notFound:
          return TapRoute.notFound(selector: req.selector)
        case .touchFailed:
          return TapRoute.touchFailed(selector: req.selector)
        case .lookFailed:
          return TapRoute.lookFailed(selector: req.selector)
        }
      }
    }
    // Cumulative /tree successful-serve counter for the
    // `X-Tree-Snapshot-Refresh-Count` response header. Consumers
    // debugging batch snapshot drift need a monotonic signal that the
    // runner is (or isn't) doing fresh work.
    // Simple @unchecked-Sendable wrapper around an atomic counter.
    final class TreeServeCounter: @unchecked Sendable {
      private let lock = NSLock()
      private var value: UInt64 = 0
      func advance() -> UInt64 {
        lock.lock(); defer { lock.unlock() }
        value &+= 1
        return value
      }
    }
    let treeServeCounter = TreeServeCounter()
    // LONGEST WAIT /tree: 8000 ms — the all-windows walk stops at its 8 s budget
    await server.appendRoute("GET /tree") { request in
      // snapshotHandler calls XCUIApplication.snapshot(), which throws
      // under modal masking; the trampoline surfaces it. Categorize the
      // failure so consumers get an actionable `reason` + `hint` in the
      // error envelope. The
      // fallback (used when the guarded closure throws entirely) stays
      // as the `.unknown` category — we don't have process state to
      // discriminate from that path.
      return await Self.contextGuardedResponse(
        request: request,
        fallback: TreeRoute.unavailable(
          reason: .driverDisconnected,
          hint: AppUnavailableReason.driverDisconnected.defaultHint
        )
      ) {
        // App-alive suppression short-circuit. When the
        // target bundle is known-dead (observed XCTIssue in the last
        // 20 s), return unavailable without running XCUIQuery. This
        // cuts the /tree firehose that continues after an app crash.
        if let cache = Self.currentAppAliveCache,
           let bundleId = Self.currentContext.bundleId,
           await cache.isSuppressed(bundleId: bundleId) {
          // Cache-suppressed means we observed an XCTIssue about the
          // app not running. Most likely
          // `crashed-during-init` (process was up, then died); could
          // also be an XCUITest race that the re-probe cycle will
          // resolve. Ship `crashed-during-init` as the best guess so
          // consumers know to look at .ips first.
          return TreeRoute.unavailable(
            reason: .crashedDuringInit,
            hint: AppUnavailableReason.crashedDuringInit.defaultHint
          )
        }
        // Time the snapshotHandler call end-to-end for
        // the `X-Tree-Snapshot-Wall-Ms` header. Trending upward = the
        // underlying XCUITest snapshot pipeline is bogging down.
        let snapStart = Date()
        guard let snap = await snapshotHandler(request.query["include"]) else {
          // snapshotHandler returned nil without throwing. Ask the
          // UITest-provided inference closure (set as
          // `currentUnavailableReasonInferer` task-local at boot when
          // the UITest target supports categorization). If the closure
          // isn't wired, fall back to `.aliveButTreeEmpty`
          // as the best guess — the most common consumer-observed
          // case is "process foreground but a11y tree came back
          // empty" (splash screen or sparse annotation) rather than
          // "process actually crashed".
          let inferredReason: AppUnavailableReason
          if let inferer = Self.currentUnavailableReasonInferer {
            inferredReason = await inferer(Self.currentContext.bundleId)
          } else {
            inferredReason = .aliveButTreeEmpty
          }
          return TreeRoute.unavailable(
            reason: inferredReason,
            hint: inferredReason.defaultHint
          )
        }
        let snapWallMs = UInt64(Date().timeIntervalSince(snapStart) * 1000)
        let refreshCount = treeServeCounter.advance()
        let payload = TreeRoute.serialize(
          snap.root,
          logSink: { line in
            FileHandle.standardError.write(Data((line + "\n").utf8))
          }
        )
        // Emit tree size + node count as response headers so SDK
        // can record hot-spot data without changing the JSON wire shape,
        // plus the snapshot refresh count + wall-ms.
        return TreeRoute.successWithMeta(
          payload,
          sizeBytes: payload.count,
          nodeCount: TreeRoute.countNodes(snap.root),
          snapshotRefreshCount: refreshCount,
          snapshotWallMs: snapWallMs
        )
      }
    }
  }
}

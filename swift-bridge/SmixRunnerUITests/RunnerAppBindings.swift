import XCTest
import SmixRunnerCore

struct RunnerAppBindings {
  let resolveApp: @Sendable () async -> XCUIApplication
  let maybeActivate: @Sendable (String, XCUIApplication) async -> Bool
  let store: RunnerSessions
  let cachedAppFrame: CGRect

  static func make(app: XCUIApplication, bundleId: String) -> RunnerAppBindings {
    // Capture app.frame ONCE per runner lifetime. XCUIApplication
    // .frame internally triggers a light snapshot (~50-150ms); for our default
    // tap dispatch (Settings is portrait-only, window doesn't resize across taps)
    // the value is invariant. Cache here so each tapHandler invocation only pays
    // for element resolution + element.frame read, not the global app.frame read.
    //
    // Cache is now per-bundle so a client that switches the target app
    // mid-session via `App-Bundle-Id` header doesn't get the wrong-app frame.
    // The default (boot-time) entry is seeded here; subsequent per-bundle
    // entries are populated lazily inside handlers.
    // The raw frame: turned to the app's layout where it is read, because
    // asking the app for its orientation here, straight after launch,
    // brought the runner down ("Current context must not be nil").
    var cachedAppFrames: [String: CGRect] = [bundleId: app.frame]
    let cachedAppFramesLock = NSLock()

    // Per-request target-app resolver. Reads the task-local
    // `RequestContext` set by `SmixRunnerServer.contextGuardedResponse`
    // from the `App-Bundle-Id` / `App-Activate` request headers. When
    // the client asks to talk to a bundle id different from the
    // runner-bound default, this returns a freshly-bound
    // XCUIApplication for that bundle; when `App-Activate: true` is
    // present, the target is activated first to recover from stale
    // foreground states.
    //
    // Absent headers → default `RequestContext` → returns the cached
    // boot-time `app`.
    //
    // The resolver is `async` because `.activate()` is main-actor
    // isolated on iOS 26+ SDKs; calling it off-main raises
    // `NSInternalInconsistencyException`.
    //
    // Per-bundle-id activation rate limit. Without it,
    // every request carrying `App-Activate: true` triggers an
    // `.activate()` call. Long-running gates (visual / perf
    // regression, ~340 s of continuous requests) accumulated ~1000+
    // activate calls, exhausting XCTest process arbitration on
    // iOS 26.5+ and crashing `test_runForever()` mid-run. The
    // rate-limit records the last activate timestamp per bundle-id
    // and skips redundant activations within a 5 s window. Recovery
    // semantics preserved: after 5 s of silence a subsequent
    // `App-Activate: true` re-issues the call, so a foreground steal
    // by SpringBoard is auto-recovered within the same window.
    var lastActivatedAt: [String: Date] = [:]
    let lastActivatedAtLock = NSLock()
    let activationCooldown: TimeInterval = 5.0
    let maybeActivate: @Sendable (String, XCUIApplication) async -> Bool = { bundleKey, target in
      let now = Date()
      let shouldActivate: Bool = {
        lastActivatedAtLock.lock()
        defer { lastActivatedAtLock.unlock() }
        if let last = lastActivatedAt[bundleKey], now.timeIntervalSince(last) < activationCooldown {
          return false
        }
        lastActivatedAt[bundleKey] = now
        return true
      }()
      if shouldActivate {
        await SmixRunnerServer.onMain {
          target.activate()
        }
      }
      return shouldActivate
    }
    let store = RunnerSessions(app: app, bundleId: bundleId)
    let resolveAppUnremembered: @Sendable () async -> XCUIApplication = {
      let ctx = SmixRunnerServer.currentContext
      // Session-Id header path — hit the session table, no activation.
      if let sid = ctx.sessionId {
        let entry = store.touch(sid)
        if let entry = entry {
          return entry.app
        }
        // unknown session id: fall through to the bundle id the request named
      }
      if let b = ctx.bundleId, b != bundleId {
        let target = XCUIApplication(bundleIdentifier: b)
        if ctx.activate {
          _ = await maybeActivate(b, target)
        }
        return target
      }
      if ctx.activate {
        _ = await maybeActivate(bundleId, app)
      }
      return app
    }
    // The app a request drives, remembered for the remote, whose focus
    // is read from it (a television; nothing elsewhere).
    let resolveApp: @Sendable () async -> XCUIApplication = {
      let app = await resolveAppUnremembered()
      smixRemember(app)
      return app
    }
    ForegroundGate.install { ctx in
      let target = await resolveApp()
      let session = ctx.sessionId.flatMap { sid -> String? in
        return store.bundle(for: sid)
      }
      let named = session ?? ctx.bundleId ?? bundleId
      return await SmixRunnerServer.onMain { appNotInFront(target, bundleId: named) }
    }

    // Per-target frame lookup. Callers that used the module-scope
    // `cachedAppFrame` pass their resolved app; this returns the
    // memoized frame or captures it lazily.
    let frameFor: @Sendable (XCUIApplication) -> CGRect = { target in
      // Bundle id keys the cache. XCUIApplication doesn't expose bundleId as
      // a public property, so fall back to `.description` (rare-lock case).
      let key = target === app
        ? bundleId
        : (SmixRunnerServer.currentContext.bundleId ?? String(describing: target))
      cachedAppFramesLock.lock()
      defer { cachedAppFramesLock.unlock() }
      if let f = cachedAppFrames[key] {
        return f
      }
      let f = target.frame
      cachedAppFrames[key] = f
      return f
    }

    // Compat shim: the tapHandler path below reads
    // `cachedAppFrame` in a couple of places; keep that name pointing at the
    // default-bundle frame until every call site is migrated to `frameFor`.
    let cachedAppFrame = cachedAppFrames[bundleId]!

    return RunnerAppBindings(resolveApp: resolveApp, maybeActivate: maybeActivate,
                             store: store, cachedAppFrame: cachedAppFrame)
  }
}

extension RunnerAppBindings {
  func sessionHandlers(
    bootAt: Date, localAppAliveCache: AppAliveCache, lifecycleCounters: LifecycleCounters,
    lastInteractiveIdsBox: LastInteractiveIdsBox
  ) -> SmixRunnerServer.SessionHandlers {
    SmixRunnerServer.SessionHandlers(
      open: { req in
        return await store.open(req, lifecycleCounters: lifecycleCounters, maybeActivate: maybeActivate)
      },
      close: { req in
        return store.close(req, lifecycleCounters: lifecycleCounters)
      },
      renew: { req in
        return await store.renew(req)
      },
      // Close every open session in the table. Used
      // by `smix runner cycle` and the supervisor auto-restart.
      // Idempotent; returns the count that was cleared.
      closeAll: {
        return store.closeAll()
      },
      // Terminate+launch the session's cached app in
      // place. Preserves session id and XCUITest binding — no
      // uninstall/install, no cross-session churn.
      relaunchApp: { req in
        return await store.relaunch(req, lifecycleCounters: lifecycleCounters)
      },
      // Enumerate every session. Snapshot the table
      // under lock, then map to summaries outside.
      list: {
        return store.list()
      },
      // Diagnostic snapshot. Runner side does not
      // shell out to `simctl` (that's the CLI process); recent
      // subprocesses stay empty on this side, and the CLI merges
      // its own client-side ring on top when it prints.
      //
      // Also snapshot the app-alive cache counters
      // (when the runner was booted with one). A log line cannot
      // distinguish "re-probe never fired" from "log line got dropped by
      // a cycle"; the counters make that a numeric question, and they
      // survive a runner cycle. `nil` when the runner opted out of
      // app-alive caching.
      // Direct-capture `localAppAliveCache` rather than the
      // task-local, and emit cumulative session lifecycle counters.
      // Always emit `aliveCache` with the
      // `wired: true` sentinel so consumers can distinguish "runner
      // has no cache" from "cache present, workload didn't fire".
      diagnostic: {
        return await store.diagnostic(bootAt: bootAt, localAppAliveCache: localAppAliveCache,
                                      lifecycleCounters: lifecycleCounters, lastInteractiveIdsBox: lastInteractiveIdsBox)
      },
      // Cooperative XCUIApplication.terminate() via
      // testmanagerd. Does NOT signal com.apple.ReportCrash — which is
      // what keeps the OS from showing an "<App> quit unexpectedly"
      // crash dialog. `simctl terminate` sends SIGKILL and triggers
      // ReportCrash; XCUIApplication.terminate() is the graceful
      // pathway. Paired with `launchApp` below via SDK-side
      // orchestration + host-side simctl sandbox wipe.
      // Cooperative XCUIApplication.terminate()
      // via testmanagerd. Detect cooperative outcome by checking that
      // `.state == .notRunning` after the call returned within a
      // reasonable window. If it doesn't, XCUIApplication likely
      // timed out and internally fell back to a hard kill — which
      // triggers `bug_type: 309` `.ips` writes.
      terminateApp: { req in
        return await store.terminate(req, lifecycleCounters: lifecycleCounters)
      },
      // Cooperative `XCUIApplication.launch()`. Applies
      // request-supplied `launchArguments` + `launchEnvironment` before
      // launching so callers can bypass scaffolding like the Expo
      // dev-launcher server picker (SDK 57 stopped auto-navigating on a
      // URL scheme). Polls `.state` for
      // `.runningForeground` up to `waitForForegroundMs` so the
      // caller's next terminate does not hit a not-yet-ready
      // process — the trigger for `bug_type: 309` `.ips` writes.
      launchApp: { req in
        return await store.launch(req, lifecycleCounters: lifecycleCounters, lastInteractiveIdsBox: lastInteractiveIdsBox)
      }
    )
  }
}

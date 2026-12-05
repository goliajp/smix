import XCTest
import SmixRunnerCore

final class RunnerSessions: @unchecked Sendable {
  private let app: XCUIApplication
  private let bundleId: String
  // Session table: a request with `Session-Id` gets the session's cached
  // XCUIApplication from `resolveApp()` and is never activated on the way,
  // unless the client asks with `POST /session/renew-activation` (rate
  // limited to one per 2 s). Without a session, activation is limited to
  // one per 5 s per bundle id.
  private let sessions: NSLock = NSLock()
  private var sessionTable: [String: SessionEntry] = [:]
  private let renewCooldown: TimeInterval = 2.0

  private let persistence = SessionPersistence()
  private func persistSessions() {
    persistence.save(sessionTable)
  }
  private func rehydrateSessions() {
    persistence.restore(into: &sessionTable, app: app, bundleId: bundleId)
  }

  init(app: XCUIApplication, bundleId: String) {
    self.app = app
    self.bundleId = bundleId
    // Rehydrate BEFORE server starts.
    sessions.lock()
    rehydrateSessions()
    sessions.unlock()
  }

  func touch(_ sid: String) -> SessionEntry? {
    sessions.lock()
    var entry = sessionTable[sid]
    // every hit refreshes the clock the idle sweep reads
    if entry != nil {
      entry!.lastAccessedAt = Date()
      sessionTable[sid] = entry!
    }
    sessions.unlock()
    return entry
  }

  func bundle(for sid: String) -> String? {
    sessions.lock()
    defer { sessions.unlock() }
    return sessionTable[sid]?.bundleId
  }

  func reap(sessionIdleTimeoutSec: TimeInterval) {
    let now = Date()
    sessions.lock()
    var reaped: [String] = []
    for (sid, entry) in sessionTable
      where now.timeIntervalSince(entry.lastAccessedAt) >= sessionIdleTimeoutSec {
      reaped.append(sid)
    }
    for sid in reaped {
      sessionTable.removeValue(forKey: sid)
    }
    if !reaped.isEmpty {
      persistSessions()
    }
    sessions.unlock()
    if !reaped.isEmpty {
      FileHandle.standardError.write(
        Data("smix-runner: idle-close sweep reaped \(reaped.count) session(s) (idle > \(Int(sessionIdleTimeoutSec))s)\n".utf8))
    }
  }

  func open(
    _ req: SessionRoute.OpenRequest, lifecycleCounters: LifecycleCounters,
    maybeActivate: @Sendable (String, XCUIApplication) async -> Bool
  ) async -> SmixRunnerServer.SessionOpenOutcome {
    // Bind (or rebind) an XCUIApplication for the requested
    // bundle. If the client asked for the runner's boot-time
    // default bundle id, reuse the existing `app` instance so
    // its cached test-driver state carries over; otherwise
    // spin up a fresh XCUIApplication.
    let target: XCUIApplication = (req.bundleId == bundleId)
      ? app
      : XCUIApplication(bundleIdentifier: req.bundleId)
    var activatedOnce = false
    if req.activate {
      activatedOnce = await maybeActivate(req.bundleId, target)
    }
    let sid = UUID().uuidString
    let now = Date()
    let entry = SessionEntry(
      bundleId: req.bundleId,
      app: target,
      lastActivatedAt: now,
      lastAccessedAt: now
    )
    sessions.lock()
    sessionTable[sid] = entry
    persistSessions()
    sessions.unlock()
    lifecycleCounters.advance { $0.openedTotal &+= 1 }
    return SmixRunnerServer.SessionOpenOutcome(
      sessionId: sid,
      activatedOnce: activatedOnce
    )
  }

  func close(_ req: SessionRoute.CloseRequest, lifecycleCounters: LifecycleCounters) -> SmixRunnerServer.SessionCloseOutcome {
    sessions.lock()
    sessionTable.removeValue(forKey: req.sessionId)
    persistSessions()
    sessions.unlock()
    lifecycleCounters.advance { $0.closedTotal &+= 1 }
    // Idempotent — unknown session id → ok=true anyway.
    return SmixRunnerServer.SessionCloseOutcome(ok: true)
  }

  func renew(_ req: SessionRoute.RenewRequest) async -> SmixRunnerServer.SessionRenewOutcome {
    sessions.lock()
    let entry = sessionTable[req.sessionId]
    sessions.unlock()
    guard var entry = entry else {
      return SmixRunnerServer.SessionRenewOutcome(
        notFound: true, ok: false, activated: false
      )
    }
    let now = Date()
    if now.timeIntervalSince(entry.lastActivatedAt) < renewCooldown {
      // Rate-limited — session known but no-op.
      return SmixRunnerServer.SessionRenewOutcome(
        notFound: false, ok: true, activated: false
      )
    }
    await SmixRunnerServer.onMain {
      entry.app.activate()
    }
    entry.lastActivatedAt = now
    sessions.lock()
    sessionTable[req.sessionId] = entry
    sessions.unlock()
    return SmixRunnerServer.SessionRenewOutcome(
      notFound: false, ok: true, activated: true
    )
  }

  func closeAll() -> SmixRunnerServer.SessionCloseAllOutcome {
    sessions.lock()
    let count = sessionTable.count
    sessionTable.removeAll()
    persistSessions()
    sessions.unlock()
    return SmixRunnerServer.SessionCloseAllOutcome(closed: count)
  }

  func relaunch(_ req: SessionRoute.RelaunchRequest, lifecycleCounters: LifecycleCounters) async -> SmixRunnerServer.SessionRelaunchOutcome {
    let start = Date()
    sessions.lock()
    let entry = sessionTable[req.sessionId]
    sessions.unlock()
    guard let entry = entry else {
      return SmixRunnerServer.SessionRelaunchOutcome(
        notFound: true, ok: false, wallMs: 0
      )
    }
    await SmixRunnerServer.onMain {
      entry.app.terminate()
      entry.app.launch()
    }
    let wallMs = UInt64(Date().timeIntervalSince(start) * 1000)
    lifecycleCounters.advance { $0.relaunchAppTotal &+= 1 }
    return SmixRunnerServer.SessionRelaunchOutcome(
      notFound: false, ok: true, wallMs: wallMs
    )
  }

  func list() -> SmixRunnerServer.SessionListOutcome {
    sessions.lock()
    let summaries: [SessionRoute.SessionSummary] = sessionTable.map { (sid, entry) in
      let ms = UInt64(entry.lastActivatedAt.timeIntervalSince1970 * 1000)
      return SessionRoute.SessionSummary(
        sessionId: sid,
        bundleId: entry.bundleId,
        openedAtMs: ms,
        lastActivatedAtMs: ms,
        interactiveNamedIds: entry.lastInteractiveNamedIds
      )
    }
    sessions.unlock()
    return SmixRunnerServer.SessionListOutcome(sessions: summaries)
  }

  func diagnostic(
    bootAt: Date, localAppAliveCache: AppAliveCache, lifecycleCounters: LifecycleCounters,
    lastInteractiveIdsBox: LastInteractiveIdsBox
  ) async -> SmixRunnerServer.DiagnosticOutcome {
    sessions.lock()
    let summaries: [SessionRoute.SessionSummary] = sessionTable.map { (sid, entry) in
      let ms = UInt64(entry.lastActivatedAt.timeIntervalSince1970 * 1000)
      return SessionRoute.SessionSummary(
        sessionId: sid,
        bundleId: entry.bundleId,
        openedAtMs: ms,
        lastActivatedAtMs: ms,
        interactiveNamedIds: entry.lastInteractiveNamedIds
      )
    }
    sessions.unlock()
    return await sessionDiagnostic(
      sessions: summaries, bootAt: bootAt, localAppAliveCache: localAppAliveCache,
      lifecycleCounters: lifecycleCounters, lastInteractiveIdsBox: lastInteractiveIdsBox)
  }

  func terminate(_ req: SessionRoute.AppLifecycleRequest, lifecycleCounters: LifecycleCounters) async -> SmixRunnerServer.SessionAppLifecycleOutcome {
    let start = Date()
    sessions.lock()
    let entry = sessionTable[req.sessionId]
    sessions.unlock()
    guard let entry = entry else {
      return SmixRunnerServer.SessionAppLifecycleOutcome(
        notFound: true, ok: false, wallMs: 0
      )
    }
    let terminatedCooperatively: Bool = await SmixRunnerServer.onMain {
      entry.app.terminate()
      // `.terminate()` is blocking; XCUIApplication waits until
      // the process observed `.notRunning` OR the framework's
      // internal ~30 s timeout. Reading `.state` here tells us
      // which happened.
      return entry.app.state == .notRunning
    }
    let wallMs = UInt64(Date().timeIntervalSince(start) * 1000)
    lifecycleCounters.advance {
      $0.terminateAppTotal &+= 1
      if terminatedCooperatively {
        $0.terminateAppViaXCUIApplication &+= 1
      } else {
        $0.terminateAppViaFallback &+= 1
      }
    }
    let terminalState: UInt8 = await SmixRunnerServer.onMain {
      UInt8(entry.app.state.rawValue)
    }
    return SmixRunnerServer.SessionAppLifecycleOutcome(
      notFound: false,
      ok: true,
      wallMs: wallMs,
      waitedMs: 0,
      terminalState: terminalState,
      terminatedCooperatively: terminatedCooperatively
    )
  }

  func launch(
    _ req: SessionRoute.AppLifecycleRequest, lifecycleCounters: LifecycleCounters,
    lastInteractiveIdsBox: LastInteractiveIdsBox
  ) async -> SmixRunnerServer.SessionAppLifecycleOutcome {
    let start = Date()
    sessions.lock()
    let entry = sessionTable[req.sessionId]
    sessions.unlock()
    guard let entry = entry else {
      return SmixRunnerServer.SessionAppLifecycleOutcome(
        notFound: true, ok: false, wallMs: 0
      )
    }
    let (launchDoneWallMs, waitedMs, reachedForeground, terminalState) = await launchSessionApplication(
      entry: entry, request: req, start: start)
    let (reachedInteractive, interactiveNamedIds) = await probeSessionInteractivity(entry: entry, request: req)
    lifecycleCounters.advance {
      $0.launchAppTotal &+= 1
      if req.waitForForegroundMs != nil && req.waitForForegroundMs != 0 {
        if reachedForeground {
          $0.launchAppReachedForeground &+= 1
        } else {
          $0.launchAppTimedOutBeforeForeground &+= 1
        }
      }
      if let ms = req.waitForInteractiveMs, ms > 0 {
        if reachedInteractive {
          $0.launchAppReachedInteractive &+= 1
        } else {
          $0.launchAppTimedOutBeforeInteractive &+= 1
        }
      }
    }
    // Persist interactiveNamedIds on the session so
    // list/diagnostic surfaces the WHICH-ids, not just the count.
    // Update happens on every launch (both success and timeout).
    // On timeout, `interactiveNamedIds` is empty — that's the
    // signal to the consumer that the gate didn't fire.
    sessions.lock()
    if var entry = sessionTable[req.sessionId] {
      entry.lastInteractiveNamedIds = interactiveNamedIds
      sessionTable[req.sessionId] = entry
      persistSessions()
    }
    sessions.unlock()
    // Mirror non-empty samples into the runner-scope
    // box so `/diagnostic/dump.runner.lastInteractiveNamedIds`
    // survives session close.
    lastInteractiveIdsBox.update(interactiveNamedIds)
    return SmixRunnerServer.SessionAppLifecycleOutcome(
      notFound: false,
      ok: true,
      wallMs: launchDoneWallMs,
      waitedMs: waitedMs,
      terminalState: terminalState,
      terminatedCooperatively: false,
      reachedInteractive: reachedInteractive,
      interactiveNamedIds: interactiveNamedIds
    )
  }
}

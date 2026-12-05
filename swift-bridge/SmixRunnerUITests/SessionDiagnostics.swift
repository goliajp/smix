import Foundation
import SmixRunnerCore

// Cumulative session lifecycle counters.
// Advance on every mutation; survive session close (unlike the
// instantaneous `sessionTable.count` view that returns 0 at
// end-of-batch and hides "was anything opened during this run").
// A final class + NSLock rather than an actor so we can access
// synchronously from inside sync handlers without stray suspend
// points, and so the counter increment is a single-line inline
// operation not an `await`.
final class LifecycleCounters: @unchecked Sendable {
  private let lock = NSLock()
  private var counters = SessionRoute.SessionLifecycleCounters()
  func advance(_ change: (inout LifecycleCountersInner) -> Void) {
    lock.lock(); defer { lock.unlock() }
    var inner = LifecycleCountersInner(from: counters)
    change(&inner)
    counters = inner.toWire()
  }
  func snapshot() -> SessionRoute.SessionLifecycleCounters {
    lock.lock(); defer { lock.unlock() }
    return counters
  }
}
// Mutable inner mirror so we can advance individual fields inside
// the `advance` closure (the wire type is immutable-let-based).
struct LifecycleCountersInner {
  var openedTotal: UInt64
  var closedTotal: UInt64
  var relaunchAppTotal: UInt64
  var terminateAppTotal: UInt64
  var terminateAppViaXCUIApplication: UInt64
  var terminateAppViaFallback: UInt64
  var launchAppTotal: UInt64
  var launchAppReachedForeground: UInt64
  var launchAppTimedOutBeforeForeground: UInt64
  // Interactive fingerprint counters.
  var launchAppReachedInteractive: UInt64
  var launchAppTimedOutBeforeInteractive: UInt64
  init(from c: SessionRoute.SessionLifecycleCounters) {
    openedTotal = c.openedTotal
    closedTotal = c.closedTotal
    relaunchAppTotal = c.relaunchAppTotal
    terminateAppTotal = c.terminateAppTotal
    terminateAppViaXCUIApplication = c.terminateAppViaXCUIApplication
    terminateAppViaFallback = c.terminateAppViaFallback
    launchAppTotal = c.launchAppTotal
    launchAppReachedForeground = c.launchAppReachedForeground
    launchAppTimedOutBeforeForeground = c.launchAppTimedOutBeforeForeground
    launchAppReachedInteractive = c.launchAppReachedInteractive
    launchAppTimedOutBeforeInteractive = c.launchAppTimedOutBeforeInteractive
  }
  func toWire() -> SessionRoute.SessionLifecycleCounters {
    SessionRoute.SessionLifecycleCounters(
      openedTotal: openedTotal,
      closedTotal: closedTotal,
      relaunchAppTotal: relaunchAppTotal,
      terminateAppTotal: terminateAppTotal,
      terminateAppViaXCUIApplication: terminateAppViaXCUIApplication,
      terminateAppViaFallback: terminateAppViaFallback,
      launchAppTotal: launchAppTotal,
      launchAppReachedForeground: launchAppReachedForeground,
      launchAppTimedOutBeforeForeground: launchAppTimedOutBeforeForeground,
      launchAppReachedInteractive: launchAppReachedInteractive,
      launchAppTimedOutBeforeInteractive: launchAppTimedOutBeforeInteractive
    )
  }
}

// Top-level `lastInteractiveNamedIds` on the diagnostic dump.
// Per-session `interactiveNamedIds` goes with the session at
// teardown, but post-mortem
// triage often runs AFTER the batch closes every session — so the
// WHICH-ids sample vanishes right when we want it. This box
// survives session-close: last non-empty snapshot across all
// launchApp completions since runner boot. Empty when no launch
// has completed with a non-empty sample yet.
final class LastInteractiveIdsBox: @unchecked Sendable {
  private let lock = NSLock()
  private var ids: [String] = []
  func update(_ next: [String]) {
    guard !next.isEmpty else { return }
    lock.lock(); defer { lock.unlock() }
    ids = next
  }
  func snapshot() -> [String] {
    lock.lock(); defer { lock.unlock() }
    return ids
  }
}

func sessionDiagnostic(
  sessions summaries: [SessionRoute.SessionSummary], bootAt: Date, localAppAliveCache: AppAliveCache,
  lifecycleCounters: LifecycleCounters, lastInteractiveIdsBox: LastInteractiveIdsBox
) async -> SmixRunnerServer.DiagnosticOutcome {
  let uptimeMs = UInt64(Date().timeIntervalSince(bootAt) * 1000)
  let c = await localAppAliveCache.counterSnapshot()
  let aliveCache = SessionRoute.AliveCacheCounters(
    wired: true,
    markDeadTotal: c.markDeadTotal,
    markAliveTotal: c.markAliveTotal,
    suppressHitTotal: c.suppressHitTotal,
    suppressMissTotal: c.suppressMissTotal,
    reprobeAttemptedTotal: c.reprobeAttemptedTotal,
    reprobeSucceededTotal: c.reprobeSucceededTotal,
    reprobeInvalidatedEarly: c.reprobeInvalidatedEarly,
    reprobeExhaustedWindow: c.reprobeExhaustedWindow
  )
  let sessionCounters = lifecycleCounters.snapshot()
  let lastInteractiveIds = lastInteractiveIdsBox.snapshot()
  return SmixRunnerServer.DiagnosticOutcome(
    snapshot: SessionRoute.DiagnosticSnapshot(
      sessions: summaries,
      simHealth: "healthy",
      supervisorPid: nil,
      uptimeMs: uptimeMs,
      aliveCache: aliveCache,
      sessionCounters: sessionCounters,
      lastInteractiveNamedIds: lastInteractiveIds
    )
  )
}

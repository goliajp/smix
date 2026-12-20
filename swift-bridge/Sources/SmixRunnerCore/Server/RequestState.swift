import FlyingFox
import Foundation

/// Per-session `/system-popups` request pacer.
///
/// The XCTest arbitration cost of `/system-popups` is 6 accessibility
/// query descents (Alert × 2, Sheet × 2, Dialog, Popover) per call. An
/// unpaced consumer has been measured driving the endpoint at ~1.7 QPS
/// across a 340 s bootstrap flow — 3400+ XCUIQuery executions on top of
/// every other route, contributing to the arbitration exhaustion that
/// preceded a SimRenderServer `brk 1` trip. This actor enforces a 500 ms
/// floor per session id (or `"default"` for header-less callers);
/// too-soon calls return `SystemPopupsRoute.tooManyRequests`.
///
/// Business-unaware. The runtime routes-side wraps it around the
/// `systemPopupsHandler` closure; consumers see a 429 when they exceed
/// the floor and back off per `Retry-After`.
public actor PopupPacer {
  private var lastCallAt: [String: Date] = [:]
  private let floor: TimeInterval

  public init(floorMs: Int = 500) {
    self.floor = TimeInterval(floorMs) / 1000.0
  }

  /// Try to take a slot for `sessionKey`. Returns the elapsed ms
  /// remaining before the next slot on failure; `nil` on success.
  public func tryTake(sessionKey: String) -> Int? {
    let now = Date()
    if let last = lastCallAt[sessionKey] {
      let elapsed = now.timeIntervalSince(last)
      if elapsed < floor {
        let remainMs = Int(((floor - elapsed) * 1000).rounded(.up))
        return remainMs
      }
    }
    lastCallAt[sessionKey] = now
    return nil
  }
}

/// Per-bundle app-alive cache.
///
/// The runner's XCUIElement query layer surfaces "Application X is not
/// running" via `XCTIssue` when the target app has crashed. Without a
/// suppression window, the runner keeps firing 6 XCUIQuery descents per
/// `/system-popups` and full a11y snapshots per `/tree` even though
/// every one will return the same failure — an arbitration firehose
/// with no product-side benefit. This actor records the bundle-id →
/// dead-until timestamp; upstream routes short-circuit during the
/// window and return empty snapshots without hitting XCUITest.
///
/// Invalidation: any subsequent `/sim/launch` or `/session/open` for
/// the same bundle-id clears the entry (the caller is asking to
/// re-establish the target).
public actor AppAliveCache {
  private var deadUntil: [String: Date] = [:]
  private let ttl: TimeInterval

  // Observability counters. A stderr log line alone cannot prove a code
  // path fired: a zero grep count is ambiguous between "path not fired"
  // and "log line dropped mid-cycle". Each mutation advances a counter
  // instead, and the counters flow through /diagnostic/dump, so "is it
  // working" becomes a numeric check.
  private var counters = Counters()

  public struct Counters: Sendable {
    /// Total calls to [`markDead`].
    public var markDeadTotal: UInt64 = 0
    /// Total calls to [`markAlive`] (both explicit unblock + re-probe).
    public var markAliveTotal: UInt64 = 0
    /// `isSuppressed` returned true (suppressed a call).
    public var suppressHitTotal: UInt64 = 0
    /// `isSuppressed` returned false (allowed a call).
    public var suppressMissTotal: UInt64 = 0
    /// A background re-probe task was spawned.
    /// Incremented by the runner-side XCTIssue observer when it
    /// spawns the polling Task.
    public var reprobeAttemptedTotal: UInt64 = 0
    /// A re-probe iteration observed the app return to running →
    /// markAlive was called from within the re-probe loop.
    public var reprobeSucceededTotal: UInt64 = 0
    /// The re-probe was invalidated mid-flight because someone else
    /// called markAlive (e.g. a fresh /session/open).
    public var reprobeInvalidatedEarly: UInt64 = 0
    /// The re-probe exhausted all 6 polling iterations without seeing
    /// the app come back — the suppression stayed and the caller is
    /// blocked.
    public var reprobeExhaustedWindow: UInt64 = 0
  }

  public init(ttlMs: Int = 20_000) {
    self.ttl = TimeInterval(ttlMs) / 1000.0
  }

  /// Mark the bundle-id as "known dead" for `ttl` seconds from now.
  public func markDead(bundleId: String) {
    deadUntil[bundleId] = Date().addingTimeInterval(ttl)
    counters.markDeadTotal &+= 1
  }

  /// Invalidate a previous "dead" mark for the given bundle. Called
  /// on `/sim/launch` and `/session/open` for the same bundle id.
  public func markAlive(bundleId: String) {
    deadUntil.removeValue(forKey: bundleId)
    counters.markAliveTotal &+= 1
  }

  /// Returns true when the caller should short-circuit XCUITest for
  /// this bundle.
  public func isSuppressed(bundleId: String) -> Bool {
    if let until = deadUntil[bundleId] {
      if Date() < until {
        counters.suppressHitTotal &+= 1
        return true
      }
      deadUntil.removeValue(forKey: bundleId)
    }
    counters.suppressMissTotal &+= 1
    return false
  }

  /// Re-probe telemetry. Called by the XCTIssue observer when it
  /// spawns a background alive-check Task.
  public func noteReprobeAttempted() {
    counters.reprobeAttemptedTotal &+= 1
  }

  /// Re-probe observed the app return to running.
  public func noteReprobeSucceeded() {
    counters.reprobeSucceededTotal &+= 1
  }

  /// Re-probe was interrupted by an external markAlive.
  public func noteReprobeInvalidatedEarly() {
    counters.reprobeInvalidatedEarly &+= 1
  }

  /// Re-probe iterations exhausted without recovery.
  public func noteReprobeExhaustedWindow() {
    counters.reprobeExhaustedWindow &+= 1
  }

  /// Snapshot counters for /diagnostic/dump. Copied
  /// out under the actor's serial context so callers see a coherent
  /// point-in-time view.
  public func counterSnapshot() -> Counters {
    return counters
  }
}

/// Server-side sim-health state, emitted on every
/// response via the `X-Sim-Health` header. Consumers on all 4 SDKs
/// parse the header and surface transitions via `Session.state` /
/// `session.on('state', ...)` / `session.stateStream` / `stateFlow`.
public actor SimHealthPublisher {
  public enum State: String, Sendable {
    case healthy
    case degraded
    case cycling
    case dead
  }

  private var state: State = .healthy

  public init(initial: State = .healthy) {
    self.state = initial
  }

  /// Cheap snapshot for the header emitter.
  public func snapshot() -> State {
    state
  }

  public func set(_ next: State) {
    state = next
  }
}

/// Per-request context propagated from HTTP headers into every
/// handler that operates on the "app under test".
///
/// **Why this exists**: binding
/// `let app = XCUIApplication(bundleIdentifier: bundleId)` once at runner
/// boot time does not work. Every handler closure captures that `app`
/// reference and uses it forever, even if the sim's foreground app changes. If
/// Preferences (or any non-target app) happens to be foreground at
/// runner boot (`TargetBundleResolver.resolve` falls back to
/// `com.apple.Preferences`), every subsequent `/tree` / `/find` call
/// asks XCUITest for a snapshot of an app that is no longer visible,
/// returning `snapshot_unavailable` forever.
///
/// **Wire**: client sends `App-Bundle-Id: <bundle>` and optionally
/// `App-Activate: true` on every request that touches the target app.
/// Runner parses headers into a `RequestContext`, sets it as a
/// `@TaskLocal`, and calls the handler. The handler reads
/// `SmixRunnerServer.currentContext` when it needs to know the target.
///
/// **Backward-compat**: absent header → `RequestContext.default` →
/// runner uses its cached boot-time `app`.
public struct RequestContext: Sendable {
  /// The bundle id the CLIENT thinks it is talking to for THIS request.
  /// nil = client didn't say (use runner-bound default).
  public let bundleId: String?
  /// If true, call `.activate()` on the resolved target before doing
  /// the operation. Auto-recovers from cases where XCUITest's implicit
  /// "app under test" resolution latched onto a stale foreground.
  public let activate: Bool
  /// The client's session id when it opened one via
  /// `POST /session/open`. When present, `resolveApp()` looks up the
  /// session's cached `XCUIApplication` and skips per-request
  /// `.activate()` regardless of `activate`. Absent → per-request
  /// rebind, rate-limited to at most one activation per 5 s per
  /// bundle-id.
  public let sessionId: String?
  /// `Look-Method`: how a tap's looks are repeated for this request.
  public let lookMethod: TargetLook.Method

  public init(
    bundleId: String? = nil, activate: Bool = false, sessionId: String? = nil,
    lookMethod: TargetLook.Method = .unlessAsked
  ) {
    self.bundleId = bundleId
    self.activate = activate
    self.sessionId = sessionId
    self.lookMethod = lookMethod
  }

  public static let `default` = RequestContext()

  /// Parse from FlyingFox request headers. Recognized keys are
  /// case-insensitive; `App-Bundle-Id`, `App-Activate`, and
  /// `Session-Id` are the canonical forms.
  public static func from(headers: HTTPHeaders) -> RequestContext {
    let bundle = headers[HTTPHeader("App-Bundle-Id")]?
      .trimmingCharacters(in: .whitespaces)
    let activateStr = headers[HTTPHeader("App-Activate")]?
      .trimmingCharacters(in: .whitespaces)
    let activate = activateStr?.lowercased() == "true" || activateStr == "1"
    let session = headers[HTTPHeader("Session-Id")]?
      .trimmingCharacters(in: .whitespaces)
    return RequestContext(
      bundleId: bundle?.isEmpty == false ? bundle : nil,
      activate: activate,
      sessionId: session?.isEmpty == false ? session : nil,
      lookMethod: headers[HTTPHeader("Look-Method")].flatMap(TargetLook.Method.init)
        ?? .unlessAsked
    )
  }
}

import FlyingFox
import Foundation

extension SmixRunnerServer {
  /// Outcome of a session-open request from the UITest handler's
  /// perspective. The runner's session table is owned by the UITest target
  /// (where XCUIApplication instances live); this DTO shape lets Core
  /// serialize the response without pulling XCUIApplication into the
  /// Package library.
  public struct SessionOpenOutcome: Sendable {
    public let sessionId: String
    public let activatedOnce: Bool
    public init(sessionId: String, activatedOnce: Bool) {
      self.sessionId = sessionId
      self.activatedOnce = activatedOnce
    }
  }

  /// Outcome of a session-close request. `ok` is always true for
  /// known sessions; unknown sessions also return true (idempotent close).
  public struct SessionCloseOutcome: Sendable {
    public let ok: Bool
    public init(ok: Bool) {
      self.ok = ok
    }
  }

  /// Outcome of a renew-activation request. `notFound = true`
  /// when the session id does not exist in the table; otherwise `ok` +
  /// `activated` (was `.activate()` actually called, or rate-limited).
  public struct SessionRenewOutcome: Sendable {
    public let notFound: Bool
    public let ok: Bool
    public let activated: Bool
    public init(notFound: Bool, ok: Bool, activated: Bool) {
      self.notFound = notFound
      self.ok = ok
      self.activated = activated
    }
  }

  /// `/session/close-all` outcome.
  public struct SessionCloseAllOutcome: Sendable {
    public let closed: Int
    public init(closed: Int) {
      self.closed = closed
    }
  }

  /// `/session/relaunch-app` outcome.
  public struct SessionRelaunchOutcome: Sendable {
    public let notFound: Bool
    public let ok: Bool
    public let wallMs: UInt64
    public init(notFound: Bool, ok: Bool, wallMs: UInt64) {
      self.notFound = notFound
      self.ok = ok
      self.wallMs = wallMs
    }
  }

  /// `/session/terminate-app` / `/session/launch-app` outcome.
  ///
  /// Carries wait-for-foreground observations (`waitedMs`,
  /// `terminalState`) and a cooperative-terminate flag
  /// (`terminatedCooperatively`) so the diagnostic dump can surface
  /// whether the terminate call went through the XCUIApplication
  /// pathway or fell back to a hard kill (bug_type 309 signal).
  ///
  /// `reachedInteractive` + `interactiveNamedIds` let `launchApp` tell
  /// "process foreground but tree unusable" (splash / dev-launcher /
  /// sparse a11y) apart from "process foreground AND probeable"
  /// numerically.
  public struct SessionAppLifecycleOutcome: Sendable {
    public let notFound: Bool
    public let ok: Bool
    public let wallMs: UInt64
    /// Wall-clock milliseconds spent in the
    /// wait-for-foreground poll loop. Zero when the caller passed
    /// `waitForForegroundMs: nil` or on terminate calls.
    public let waitedMs: UInt64
    /// Final observed `XCUIApplication.state` at the
    /// moment the handler returned. Wire-encoded as the XCTest raw
    /// value: 0 unknown / 1 notRunning / 2 runningBackgroundSuspended /
    /// 3 runningBackground / 4 runningForeground.
    public let terminalState: UInt8
    /// Set on terminate outcomes when the cooperative
    /// `XCUIApplication.terminate()` pathway observed the process
    /// `.notRunning` after the call returned. Always false on launch.
    public let terminatedCooperatively: Bool
    /// Set on `launch-app` outcomes when the
    /// interactive fingerprint (≥ `minIdentifierCount` non-ignored
    /// ax-ids in the tree) was observed within
    /// `waitForInteractiveMs`. Always false on terminate.
    public let reachedInteractive: Bool
    /// Sample of up to 8 `accessibilityIdentifier`
    /// values captured at the moment `reachedInteractive` fired.
    /// Debug aid so consumers can tell "the probe fired on the right
    /// screen" from "the probe fired on a splash-screen artifact
    /// leak". Empty otherwise.
    public let interactiveNamedIds: [String]
    public init(
      notFound: Bool,
      ok: Bool,
      wallMs: UInt64,
      waitedMs: UInt64 = 0,
      terminalState: UInt8 = 0,
      terminatedCooperatively: Bool = false,
      reachedInteractive: Bool = false,
      interactiveNamedIds: [String] = []
    ) {
      self.notFound = notFound
      self.ok = ok
      self.wallMs = wallMs
      self.waitedMs = waitedMs
      self.terminalState = terminalState
      self.terminatedCooperatively = terminatedCooperatively
      self.reachedInteractive = reachedInteractive
      self.interactiveNamedIds = interactiveNamedIds
    }
  }

  /// `/session/list` outcome.
  public struct SessionListOutcome: Sendable {
    public let sessions: [SessionRoute.SessionSummary]
    public init(sessions: [SessionRoute.SessionSummary]) {
      self.sessions = sessions
    }
  }

  /// `/diagnostic/dump` outcome.
  public struct DiagnosticOutcome: Sendable {
    public let snapshot: SessionRoute.DiagnosticSnapshot
    public init(snapshot: SessionRoute.DiagnosticSnapshot) {
      self.snapshot = snapshot
    }
  }

  /// Session lifecycle handlers. Bundled together (vs independent
  /// typealiases) because they share the session-table state in the
  /// UITest target.
  public struct SessionHandlers: Sendable {
    public let open: @Sendable (SessionRoute.OpenRequest) async -> SessionOpenOutcome
    public let close: @Sendable (SessionRoute.CloseRequest) async -> SessionCloseOutcome
    public let renew: @Sendable (SessionRoute.RenewRequest) async -> SessionRenewOutcome
    /// Invoked by `POST /session/close-all`.
    public let closeAll: @Sendable () async -> SessionCloseAllOutcome
    /// Invoked by `POST /session/relaunch-app`.
    public let relaunchApp: @Sendable (SessionRoute.RelaunchRequest) async -> SessionRelaunchOutcome
    /// Invoked by `POST /session/list`.
    public let list: @Sendable () async -> SessionListOutcome
    /// Invoked by `POST /diagnostic/dump`.
    public let diagnostic: @Sendable () async -> DiagnosticOutcome
    /// Invoked by `POST /session/terminate-app`.
    public let terminateApp: @Sendable (SessionRoute.AppLifecycleRequest) async -> SessionAppLifecycleOutcome
    /// Invoked by `POST /session/launch-app`.
    public let launchApp: @Sendable (SessionRoute.AppLifecycleRequest) async -> SessionAppLifecycleOutcome
    public init(
      open: @escaping @Sendable (SessionRoute.OpenRequest) async -> SessionOpenOutcome,
      close: @escaping @Sendable (SessionRoute.CloseRequest) async -> SessionCloseOutcome,
      renew: @escaping @Sendable (SessionRoute.RenewRequest) async -> SessionRenewOutcome,
      closeAll: @escaping @Sendable () async -> SessionCloseAllOutcome,
      relaunchApp: @escaping @Sendable (SessionRoute.RelaunchRequest) async -> SessionRelaunchOutcome,
      list: @escaping @Sendable () async -> SessionListOutcome,
      diagnostic: @escaping @Sendable () async -> DiagnosticOutcome,
      terminateApp: @escaping @Sendable (SessionRoute.AppLifecycleRequest) async -> SessionAppLifecycleOutcome,
      launchApp: @escaping @Sendable (SessionRoute.AppLifecycleRequest) async -> SessionAppLifecycleOutcome
    ) {
      self.open = open
      self.close = close
      self.renew = renew
      self.closeAll = closeAll
      self.relaunchApp = relaunchApp
      self.list = list
      self.diagnostic = diagnostic
      self.terminateApp = terminateApp
      self.launchApp = launchApp
    }
  }
}

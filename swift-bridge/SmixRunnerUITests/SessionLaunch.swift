import XCTest
import SmixRunnerCore

struct SessionEntry: Sendable {
  let bundleId: String
  let app: XCUIApplication
  var lastActivatedAt: Date
  /// Last time this session was touched by any
  /// request (Session-Id header hit in resolveApp). The
  /// idle-close sweep uses this to reap sessions that haven't
  /// been used within `sessionIdleTimeoutSec`.
  var lastAccessedAt: Date
  /// Snapshot of `interactiveNamedIds` observed on
  /// the most-recent successful `launchApp` that opted into
  /// `waitForInteractiveMs`. Empty on session open + on launches
  /// where reachedInteractive was false. Persisted per-session
  /// so `smix diagnostic dump` / `session/list` can surface WHICH
  /// ax-ids fired the interactive gate, not just the count.
  var lastInteractiveNamedIds: [String] = []
}

func launchSessionApplication(
  entry: SessionEntry, request req: SessionRoute.AppLifecycleRequest, start: Date
) async -> (wallMs: UInt64, waitedMs: UInt64, reachedForeground: Bool, terminalState: UInt8) {
  await SmixRunnerServer.onMain {
    // Empty args / empty env leave whatever the runner had
    // cached, which is initially empty.
    entry.app.launchArguments = req.args
    entry.app.launchEnvironment = req.env
    entry.app.launch()
  }
  let launchDoneWallMs = UInt64(Date().timeIntervalSince(start) * 1000)
  var waitedMs: UInt64 = 0
  var reachedForeground = false
  if let deadlineMs = req.waitForForegroundMs, deadlineMs > 0 {
    let waitStart = Date()
    let pollIntervalNs: UInt64 = 250_000_000  // 250 ms
    let budget = PollBudget(limit: Double(deadlineMs) / 1000, start: waitStart)
    while true {
      let began = budget.look()
      let state = await SmixRunnerServer.onMain { entry.app.state }
      if state == .runningForeground {
        reachedForeground = true
        break
      }
      if budget.spent(by: began) { break }
      try? await Task.sleep(nanoseconds: pollIntervalNs)
    }
    waitedMs = UInt64(Date().timeIntervalSince(waitStart) * 1000)
  }
  let terminalState: UInt8 = await SmixRunnerServer.onMain {
    UInt8(entry.app.state.rawValue)
  }
  return (launchDoneWallMs, waitedMs, reachedForeground, terminalState)
}

func probeSessionInteractivity(
  entry: SessionEntry, request req: SessionRoute.AppLifecycleRequest
) async -> (reached: Bool, identifiers: [String]) {
  // Interactive fingerprint probe.
  // After foreground is observed (or immediately if the
  // caller didn't request a foreground wait), poll the a11y
  // tree at 500 ms cadence looking for ≥ minIdentifierCount
  // descendants with a non-empty accessibilityIdentifier
  // that isn't in the interactive-probe ignore-list.
  //
  // Fires `reachedInteractive = true` on first match; capture
  // up to 8 observed ax-ids for debug attribution. On
  // timeout: reachedInteractive stays false, counter
  // `launchAppTimedOutBeforeInteractive` +1. Per Q8 answer
  // (a): `launchApp` still returns success either way —
  // consumer detects the "up but unusable" state via the
  // counter delta, not via a hard failure.
  //
  // Ignore-list + minIdentifierCount come from
  // `.smix/config.yaml interactiveProbe: {...}` forwarded to
  // the runner via SMIX_INTERACTIVE_PROBE_JSON. Missing env
  // = defaults: minIdentifierCount 3, ignore [SplashScreenLogo].
  var reachedInteractive = false
  var interactiveNamedIds: [String] = []
  if let interactiveDeadlineMs = req.waitForInteractiveMs,
     interactiveDeadlineMs > 0 {
    let probeConfig = InteractiveProbeConfig.fromEnv()
    // The target app's own bundle id never counts as
    // interactivity evidence: the application root node carries
    // identifier == bundleId on EVERY app, so leaving it in the
    // sample inflates the count by one for free. Merge it into
    // the ignore set dynamically instead of asking each
    // consumer to configure their own bundle id away.
    let effectiveIgnore = probeConfig.ignore.union([entry.bundleId])
    let interactivePollNs: UInt64 = 500_000_000  // 500 ms
    let budget = PollBudget(limit: Double(interactiveDeadlineMs) / 1000)
    while true {
      let began = budget.look()
      let observed: [String] = await SmixRunnerServer.onMain {
        // Enumerating via
        // `descendants(matching:).element(boundBy: i)` does NOT
        // work here, even with a fresh snapshot each iteration:
        // that call is XCTest-lazy, so the element resolves at
        // access time against the CURRENT (possibly
        // re-snapshotted) tree. When the tree shrinks
        // mid-iteration — a stopApp followed by an openLink into
        // the dev-launcher will do it — XCTest raises the
        // unrecoverable assertion "No matches found for Element
        // at index N", killing test_runForever.
        //
        // Walking the frozen `XCUIElementSnapshot` instead is
        // safe: snap is an in-memory object, so there is no
        // XCUITest re-resolution during the walk and a shrinking
        // tree between iterations cannot crash it. This is the
        // same pattern the runner uses for modal popup collection
        // (see collectPopupNodes below) and
        // FocusedIdentifier.find. Taking the snapshot still
        // forces XCUITest to re-scrape the a11y hierarchy from
        // scratch, which is what keeps each iteration fresh.
        guard let snap = try? entry.app.snapshot() else {
          return []
        }
        var ids: [String] = []
        var enumerated = 0
        let enumCap = 200  // pathological-tree stall guard
        collectInteractiveIds(
          snap.dictionaryRepresentation,
          ignore: effectiveIgnore,
          ids: &ids,
          enumerated: &enumerated,
          cap: enumCap
        )
        return ids
      }
      if observed.count >= probeConfig.minIdentifierCount {
        reachedInteractive = true
        // Sample up to 8 to keep the wire small.
        interactiveNamedIds = Array(observed.prefix(8))
        break
      }
      if budget.spent(by: began) { break }
      try? await Task.sleep(nanoseconds: interactivePollNs)
    }
  }
  return (reachedInteractive, interactiveNamedIds)
}

// Interactive-probe config.
//
// Runner reads `SMIX_INTERACTIVE_PROBE_JSON` at boot; consumer sets it
// via `.smix/config.yaml interactiveProbe: { minIdentifierCount, ignore }`
// which the CLI JSON-encodes and forwards as
// `TEST_RUNNER_SMIX_INTERACTIVE_PROBE_JSON` (Xcode strips the
// `TEST_RUNNER_` prefix; runner sees `SMIX_INTERACTIVE_PROBE_JSON`).
//
// When missing / malformed, falls back to bundled defaults:
// `minIdentifierCount: 3`, `ignore: [SplashScreenLogo]`.
// "SplashScreenLogo" is the generic Expo splash-screen a11y id —
// present in every Expo app during the pre-JS-mount window, never
// evidence of interactivity.
//
// The target app's own bundle id is ALWAYS ignored dynamically at probe
// time rather than being listed here: every app's root node carries
// identifier == bundleId, so counting it toward minIdentifierCount is a
// semantic bug, not something to configure per app.
struct InteractiveProbeConfig {
  let minIdentifierCount: Int
  let ignore: Set<String>

  static let bundledDefault = InteractiveProbeConfig(
    minIdentifierCount: 3,
    ignore: ["SplashScreenLogo"]
  )

  static func fromEnv() -> InteractiveProbeConfig {
    guard let raw = ProcessInfo.processInfo.environment["SMIX_INTERACTIVE_PROBE_JSON"],
          !raw.isEmpty,
          let data = raw.data(using: .utf8)
    else {
      return bundledDefault
    }
    struct Wire: Decodable {
      let minIdentifierCount: Int?
      let ignore: [String]?
    }
    guard let parsed = try? JSONDecoder().decode(Wire.self, from: data) else {
      return bundledDefault
    }
    return InteractiveProbeConfig(
      minIdentifierCount: max(1, parsed.minIdentifierCount ?? 3),
      ignore: Set(parsed.ignore ?? ["SplashScreenLogo"])
    )
  }
}


/// Recursive walk over
/// `XCUIElementSnapshot.dictionaryRepresentation` to collect every
/// non-empty `accessibilityIdentifier` in the tree that is NOT in the
/// caller-supplied ignore list. Same pattern as
/// [`collectPopupNodes`] below — nothing about it re-invokes XCUITest,
/// so a tree that shrinks or grows between the outer poll iterations
/// can't crash the loop.
///
/// The `enumerated`/`cap` counter is a pathological-tree stall guard
/// (large lists could otherwise hold the run loop for seconds); once
/// hit we stop walking, but the accumulated `ids` up to that point
/// are still valid.
private func collectInteractiveIds(
  _ node: [XCUIElement.AttributeName: Any],
  ignore: Set<String>,
  ids: inout [String],
  enumerated: inout Int,
  cap: Int
) {
  if enumerated >= cap { return }
  enumerated += 1
  func val(_ k: String) -> Any? { node[XCUIElement.AttributeName(rawValue: k)] }
  if let id = val("identifier") as? String, !id.isEmpty, !ignore.contains(id) {
    ids.append(id)
  }
  if let kids = val("children") as? [[XCUIElement.AttributeName: Any]] {
    for k in kids {
      collectInteractiveIds(k, ignore: ignore, ids: &ids, enumerated: &enumerated, cap: cap)
      if enumerated >= cap { return }
    }
  }
}

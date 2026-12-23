use std::fmt;

use crate::*;

// -------------------- /session/* wire shape ------------------------------
//
// Session lifecycle addresses the "activation storm" root cause: without a
// session the runner re-binds + `.activate()`s an `XCUIApplication` on every
// request whose `App-Activate: true` header is set. Long-running gates (visual /
// perf regression) accumulate thousands of activate calls, exhausting
// XCTest process arbitration on iOS 26.5+ and crashing `test_runForever()`
// mid-run. Sessions replace that with a one-shot lifecycle: open once,
// runner caches the binding + activates at most on transition or via
// explicit renew, close when the client is done.
//
// Wire compat: absent `Session-Id: <id>` header on any request falls
// through to the legacy per-request `resolveApp()` path, now itself
// rate-limited to at most one `.activate()` per 5 s per bundle-id (which
// is enough to keep the recovery-from-drift semantic of the original
// design without producing the storm).

/// `POST /session/open` request body.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOpenRequest {
    /// Bundle id (iOS) / package name (Android) the session is bound to.
    /// Empty string means "use the runner's boot-time default", which is
    /// almost always `com.apple.Preferences` — usable for testing but
    /// probably not what the client wants.
    #[serde(default)]
    pub bundle_id: String,
    /// If true, the runner calls `.activate()` once as part of the open,
    /// synchronously, before returning. Idiomatic for gates that want
    /// the target app foregrounded before the first `/tap` fires.
    #[serde(default)]
    pub activate: bool,
}

/// `POST /session/open` response body.
///
/// The returned `session_id` becomes the value of the `Session-Id`
/// request header on every subsequent request that should share this
/// session's cached app binding.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOpenResponse {
    /// Opaque token; treat as a stable string identifier. UUID today.
    pub session_id: String,
    /// Whether the runner issued an initial `.activate()` on open.
    /// Mirrors the request's `activate` field unless the runner
    /// rate-limited it (e.g. same bundle-id was activated within the
    /// last 5 s from a prior session).
    #[serde(default)]
    pub activated_once: bool,
    /// Server-side epoch millis at open. Consumers pair this with
    /// downstream `sessionUptimeMs` sidecar fields to reconstruct
    /// session timelines.
    #[serde(default)]
    pub server_time_ms: u64,
}

/// `POST /session/close` request body.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCloseRequest {
    /// Session to close. Absent / unknown / already-closed sessions
    /// return 200 with `ok=true` — idempotent.
    pub session_id: String,
}

/// `POST /session/close` response body.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCloseResponse {
    /// True unless the runner failed to remove the session cache entry.
    /// Not a "session was known" flag — closing an unknown session is
    /// idempotent success.
    pub ok: bool,
}

/// `POST /session/renew-activation` request body.
///
/// Client-side escape hatch when the client detects target-app drift
/// (e.g. `/tree` returned `snapshot_unavailable`, or a foreground steal
/// by SpringBoard). The runner re-issues `.activate()` on the cached
/// binding subject to the same 5 s / bundle-id rate limit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRenewActivationRequest {
    /// Session to renew. Unknown session → 404.
    pub session_id: String,
}

/// `POST /session/renew-activation` response body.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRenewActivationResponse {
    /// True on success (session known + not-rate-limited).
    pub ok: bool,
    /// Whether the runner actually issued `.activate()` this call, or
    /// suppressed it because the previous activation was within the
    /// rate-limit window. `ok=true, activated=false` is a valid outcome
    /// meaning "session is fresh enough, no-op".
    #[serde(default)]
    pub activated: bool,
}

/// `POST /session/close-all` — backs `smix runner cycle`. Runner-side
/// clears every open session and returns the count that was cleared.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCloseAllResponse {
    /// True on success (idempotent — closing an empty session table
    /// is not an error).
    pub ok: bool,
    /// Number of sessions closed.
    #[serde(default)]
    pub closed: u32,
}

/// `POST /session/relaunch-app` request body.
///
/// Instructs the runner to `terminate()` + `launch()` the session's
/// cached `XCUIApplication` binding IN PLACE — same test-host process,
/// same session id, same XCUITest binding. Used to recover from a
/// downstream app crash without cycling the entire runner.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRelaunchAppRequest {
    /// Session whose cached binding will be relaunched.
    pub session_id: String,
}

/// `POST /session/relaunch-app` response body.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRelaunchAppResponse {
    /// True on success (session known + relaunch cycle completed).
    pub ok: bool,
    /// Wall-clock milliseconds the terminate+launch cycle took.
    #[serde(default)]
    pub wall_ms: u64,
}

/// Request body shared by `POST /session/terminate-app` and
/// `POST /session/launch-app`.
///
/// Carries launch-argument / launch-environment injection so consumers
/// can bypass scaffolding like Expo dev-launcher server pickers that
/// vanish on clearAppData (SDK 57 stops auto-navigating on URL scheme).
// Not `#[non_exhaustive]` — consumers construct these directly. Wire
// evolution is handled by `#[serde(default)]` on each field, so
// adding a field is source-compatible for anyone using
// `..Default::default()` in their struct literal (idiomatic pattern
// in the SDK). The response variant DOES carry `#[non_exhaustive]`
// because consumers only READ it, not construct.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionAppLifecycleRequest {
    /// Session whose cached `XCUIApplication` binding will be acted on.
    pub session_id: String,
    /// launchArguments passed to `XCUIApplication.launch()`. Empty vec
    /// leaves whatever the runner already had cached on
    /// `entry.app.launchArguments` (empty by default).
    /// Ignored by `/session/terminate-app`.
    #[serde(default)]
    pub args: Vec<String>,
    /// launchEnvironment passed to `XCUIApplication.launch()`. Empty map
    /// leaves the runner's cached environment untouched. Ignored by
    /// `/session/terminate-app`.
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    /// After `.launch()` dispatches, poll `XCUIApplication.state` at
    /// 250 ms cadence until `.runningForeground` (or timeout). Prevents
    /// callers from firing a subsequent terminateApp before the process
    /// has signalled launchd ready — the root cause of
    /// `bug_type: 309 exec_terminated_before_ready` `.ips` writes.
    /// `None` = fire-and-return semantics; `Some(0)` = wait one
    /// iteration then return terminal state (useful for tests).
    /// Default: `Some(15000)` at the SDK layer.
    #[serde(default)]
    pub wait_for_foreground_ms: Option<u64>,
    /// After `.runningForeground` is observed (or immediately when
    /// `wait_for_foreground_ms == None`), poll the a11y tree at 500 ms
    /// cadence looking for ≥ `minIdentifierCount` descendants with a
    /// non-empty `accessibilityIdentifier` NOT in the interactive-probe
    /// ignore list. Fires `launchAppReachedInteractive` when found; on
    /// timeout fires `launchAppTimedOutBeforeInteractive`. Both counters
    /// live on [`SessionLifecycleCounters`].
    ///
    /// `None` = fire-and-return (no interactive polling). Consumer config
    /// `.smix/config.yaml interactiveProbe: { minIdentifierCount, ignore: [...] }`
    /// forwards to the runner via `TEST_RUNNER_SMIX_INTERACTIVE_PROBE_JSON`
    /// at boot; defaults are `minIdentifierCount: 3` and
    /// `ignore: ["SplashScreenLogo"]`.
    #[serde(default)]
    pub wait_for_interactive_ms: Option<u64>,
}

/// A variable's value can be a secret: `env` is said by its names.
impl fmt::Debug for SessionAppLifecycleRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let SessionAppLifecycleRequest {
            session_id,
            args,
            env,
            wait_for_foreground_ms,
            wait_for_interactive_ms,
        } = self;
        f.debug_struct("SessionAppLifecycleRequest")
            .field("session_id", session_id)
            .field("args", args)
            .field("env", &env.keys().collect::<Vec<_>>())
            .field("wait_for_foreground_ms", wait_for_foreground_ms)
            .field("wait_for_interactive_ms", wait_for_interactive_ms)
            .finish()
    }
}

/// Response for `POST /session/terminate-app` and
/// `POST /session/launch-app`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SessionAppLifecycleResponse {
    /// True on success.
    pub ok: bool,
    /// Wall-clock milliseconds the terminate or launch took.
    #[serde(default)]
    pub wall_ms: u64,
    /// Wall-clock milliseconds spent inside the wait-for-foreground
    /// loop. Zero when the caller passed `wait_for_foreground_ms: 0`
    /// or when the runner does not implement the wait.
    #[serde(default)]
    pub waited_ms: u64,
    /// Final observed `XCUIApplication.state` at the moment the runner
    /// returned. Wire-encoded as the raw `Int` value XCTest uses:
    /// `0` unknown, `1` notRunning, `2` runningBackgroundSuspended,
    /// `3` runningBackground, `4` runningForeground. Zero when the
    /// caller opted out or the runner does not implement the wait.
    #[serde(default)]
    pub terminal_state: u8,
    /// Set when the runner observed cooperative
    /// termination (`XCUIApplication.terminate()` observed
    /// `.notRunning` before timeout). `false` on `terminate-app` when
    /// the runner had to fall back to a hard signal.
    /// Only meaningful on `terminate-app` responses; `false` on
    /// `launch-app`.
    #[serde(default)]
    pub terminated_cooperatively: bool,
    /// Set on `launch-app` responses when the
    /// interactive-probe (≥ `minIdentifierCount` non-empty ax-ids
    /// outside the ignore list) fired inside `wait_for_interactive_ms`.
    /// `false` when the caller didn't set `wait_for_interactive_ms`
    /// OR when polling timed out without observing the interactive
    /// fingerprint.
    #[serde(default)]
    pub reached_interactive: bool,
    /// Sample of up to 8 `accessibilityIdentifier`
    /// values observed at the moment `reached_interactive` fired.
    /// Non-normative; useful for consumers debugging "did my
    /// interactive probe fire on the right screen". Empty when
    /// `reached_interactive == false` or the caller didn't set
    /// `wait_for_interactive_ms`.
    #[serde(default)]
    pub interactive_named_ids: Vec<String>,
}

/// One entry in `POST /session/list` response.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    /// Session id.
    pub session_id: String,
    /// Bundle id the session's XCUIApplication is bound to.
    pub bundle_id: String,
    /// Epoch millis of open time.
    #[serde(default)]
    pub opened_at_ms: u64,
    /// Epoch millis of last `.activate()` on this session (renew or
    /// open). Distinct from the runner-internal `lastAccessedAt` used
    /// by the idle-close sweep.
    #[serde(default)]
    pub last_activated_at_ms: u64,
    /// Last non-empty interactive-probe sample of named accessibility
    /// ids seen for this session's app. The runner sent this on every
    /// list/diagnostic entry (and this crate's own docs referenced it)
    /// while the struct lacked the field, so serde silently dropped it.
    #[serde(default)]
    pub interactive_named_ids: Vec<String>,
}

/// `POST /session/list` response body.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionListResponse {
    /// Every session currently known to the runner.
    #[serde(default)]
    pub sessions: Vec<SessionSummary>,
}

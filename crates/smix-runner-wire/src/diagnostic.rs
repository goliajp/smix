use crate::*;

/// One entry in the subprocess ring buffer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubprocessRecord {
    /// argv passed to the invoked binary.
    pub argv: Vec<String>,
    /// Exit code; `None` when the process failed to spawn.
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// Wall-clock milliseconds.
    #[serde(default)]
    pub wall_ms: u64,
    /// First 256 bytes of stderr.
    #[serde(default)]
    pub stderr_head: String,
    /// Epoch millis when the invocation completed.
    #[serde(default)]
    pub timestamp_ms: u64,
}

/// App-alive cache observability counters.
/// Always emitted (even when the runner was booted without an
/// `appAliveCache` — `wired: false` sentinel + all-zero counters).
/// Consumers use `wired` to distinguish "workload never fired the
/// re-probe path" from "runner version predates this observability".
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct AliveCacheCounters {
    /// `false` sentinel — either the runner omits the field entirely
    /// or it was booted without a cache. When `true`, the field values
    /// reflect an actual live cache.
    #[serde(default)]
    pub wired: bool,
    /// Total calls to `AppAliveCache::markDead`.
    #[serde(default)]
    pub mark_dead_total: u64,
    /// Total calls to `AppAliveCache::markAlive` (explicit + re-probe-success).
    #[serde(default)]
    pub mark_alive_total: u64,
    /// `isSuppressed` returned true — a call was short-circuited.
    #[serde(default)]
    pub suppress_hit_total: u64,
    /// `isSuppressed` returned false — a call was allowed through.
    #[serde(default)]
    pub suppress_miss_total: u64,
    /// Re-probe Task spawned.
    #[serde(default)]
    pub reprobe_attempted_total: u64,
    /// Re-probe observed target return to running.
    #[serde(default)]
    pub reprobe_succeeded_total: u64,
    /// Re-probe was invalidated mid-flight by external markAlive.
    #[serde(default)]
    pub reprobe_invalidated_early: u64,
    /// Re-probe ran all 6 iterations without recovery.
    #[serde(default)]
    pub reprobe_exhausted_window: u64,
}

/// Cumulative session lifecycle counters.
///
/// Unlike the instantaneous `sessions: Vec<SessionSummary>` view,
/// these are advanced on every mutation and survive `close`. The split
/// `terminate_app_via_xcuiapplication` / `terminate_app_via_fallback`
/// counters answer "did clearAppData actually use the cooperative
/// pathway or fall back to SIGKILL".
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SessionLifecycleCounters {
    /// Total `POST /session/open` outcomes.
    #[serde(default)]
    pub opened_total: u64,
    /// Total `POST /session/close` outcomes (idempotent — includes closes
    /// of unknown sessions).
    #[serde(default)]
    pub closed_total: u64,
    /// Total `POST /session/relaunch-app` outcomes.
    #[serde(default)]
    pub relaunch_app_total: u64,
    /// Total `POST /session/terminate-app` outcomes.
    #[serde(default)]
    pub terminate_app_total: u64,
    /// Terminate calls that observed the target `.notRunning` before
    /// the XCUIApplication timeout — cooperative pathway succeeded.
    #[serde(default)]
    pub terminate_app_via_xcuiapplication: u64,
    /// Terminate calls where XCUIApplication timed out and the runner
    /// fell back to a hard-kill pathway. `> 0` is the smoking gun for
    /// a non-cooperative teardown.
    #[serde(default)]
    pub terminate_app_via_fallback: u64,
    /// Total `POST /session/launch-app` outcomes.
    #[serde(default)]
    pub launch_app_total: u64,
    /// Launch calls that observed `.runningForeground` inside the
    /// requested `wait_for_foreground_ms` window.
    #[serde(default)]
    pub launch_app_reached_foreground: u64,
    /// Launch calls that timed out waiting for foreground.
    #[serde(default)]
    pub launch_app_timed_out_before_foreground: u64,
    /// Total `resetAppData` verbs dispatched (URL-scheme JS-wipe
    /// pattern, separate from `clearAppData`'s container-wipe pathway).
    #[serde(default)]
    pub reset_app_data_total: u64,
    /// resetAppData calls where the completion
    /// signal (log-line pattern match on the metro log tail) never
    /// arrived inside the timeout window. `> 0` = the URL fired but
    /// the app didn't emit the expected `[dev] reset-complete` line.
    #[serde(default)]
    pub reset_app_data_timed_out: u64,
    /// Launch calls that observed the
    /// interactive fingerprint (`≥ minIdentifierCount` non-ignored
    /// ax-ids in the a11y tree) inside `wait_for_interactive_ms`.
    /// Distinct from `launch_app_reached_foreground` which only
    /// tracks process state, not tree probeability.
    #[serde(default)]
    pub launch_app_reached_interactive: u64,
    /// Launch calls that timed out waiting for the interactive
    /// fingerprint. Non-zero = "process foreground but tree unusable"
    /// — typically a splash screen whose descendants are all unnamed.
    #[serde(default)]
    pub launch_app_timed_out_before_interactive: u64,
}

/// Per-flow attempt attribution. Populated by
/// `smix run --retry <N>` (default 1) as each flow completes; carries
/// through `/diagnostic/dump` so consumers can attribute a `.ips` to
/// a specific retry rather than a whole batch.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct FlowAttemptRecord {
    /// Flow name (yaml basename or explicit id).
    #[serde(default)]
    pub flow_name: String,
    /// Ordered attempts. Retry #0 is the first try; retry #1 is
    /// second; etc.
    #[serde(default)]
    pub attempts: Vec<FlowAttempt>,
}

/// One attempt within a flow (see [`FlowAttemptRecord`]).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct FlowAttempt {
    /// Zero-based retry index. `0` = first try.
    #[serde(default)]
    pub attempt_index: u32,
    /// Overall outcome: "ok" / "timeout" / "error" / "crashed".
    #[serde(default)]
    pub status: String,
    /// Free-form error class code when non-ok (e.g., "TIMEOUT",
    /// "DRIVER_ERROR", "APP_UNAVAILABLE"). Empty on success.
    #[serde(default)]
    pub error_class: Option<String>,
    /// If a `.ips` file appeared under `~/Library/Logs/DiagnosticReports/`
    /// during this attempt's window, its filename. Consumers grep for
    /// this to tie a crash-report to a specific retry.
    #[serde(default)]
    pub ips_generated: Option<String>,
    /// Wall-clock milliseconds this attempt ran.
    #[serde(default)]
    pub wall_ms: u64,
}

/// `POST /diagnostic/dump` response body.
///
/// Snapshot of the runner's runtime state: recent subprocess
/// invocations, currently-open sessions, sim health state, supervisor
/// pid, plus the always-emitted app-alive cache + cumulative session
/// lifecycle counters that answer "is the observability instrumented?"
/// as a numeric question, not a grep for a log line that may or may
/// not survive a supervisor cycle.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DiagnosticDumpResponse {
    /// Recent `xcrun simctl` invocations recorded by the runner's
    /// subprocess ring buffer. Ordered oldest → newest, capped at 128.
    #[serde(default)]
    pub recent_subprocesses: Vec<SubprocessRecord>,
    /// Every session currently known to the runner (mirrors
    /// `/session/list`; embedded here for one-shot dump).
    #[serde(default)]
    pub sessions: Vec<SessionSummary>,
    /// Coarse sim-health classification at dump time.
    #[serde(default)]
    pub sim_health: String,
    /// Pid of the supervisor sidecar, when spawned via
    /// `smix runner up --supervise`.
    #[serde(default)]
    pub supervisor_pid: Option<u32>,
    /// Runner wall-clock uptime in milliseconds.
    #[serde(default)]
    pub uptime_ms: u64,
    /// Always-present. `wired=false` when the runner didn't have an
    /// `AppAliveCache` wired at boot (opt-out) or doesn't implement
    /// this observability. When `wired=true`, the counter
    /// fields reflect an actual live cache — even all-zero is
    /// meaningful ("workload didn't fire the re-probe path").
    #[serde(default)]
    pub alive_cache: AliveCacheCounters,
    /// Cumulative session lifecycle counters. Advance on every
    /// mutation, survive close, and are persisted alongside the
    /// session-persistence file so `smix runner cycle` doesn't wipe
    /// them.
    #[serde(default)]
    pub session_counters: SessionLifecycleCounters,
    /// Trailing N lines from the external
    /// metro log the CLI was told to tail (via `--metro-log <path>`
    /// on `smix run` or `smix diagnostic dump`). Empty when the CLI
    /// was not given a log path OR when the file was unreadable at
    /// dump time. Default N is 200 lines; consumer overrides with
    /// `--metro-log-tail-lines <N>`. Purely additive — a consumer
    /// ignoring this field sees no behavior change.
    #[serde(default)]
    pub metro_log_tail: Vec<String>,
    /// Retry-attribution roll-up. Populated by
    /// `smix run` when it has driven at least one flow. Each entry
    /// carries per-attempt status + errorClass + any `.ips` generated
    /// so consumers can tell "flow X passed on retry 2 after retry 1
    /// crashed" from "flow X passed on the first try". Empty when no
    /// flow context available at dump time.
    #[serde(default)]
    pub recent_flows: Vec<FlowAttemptRecord>,
    /// Most-recent `interactiveNamedIds` sample observed
    /// across all `launchApp` completions since runner boot. Survives
    /// session teardown so post-batch triage can see WHICH ax-ids
    /// triggered `reachedInteractive` on the last observed launch,
    /// not just the count. Empty when no launch this run.
    ///
    /// Per-session values remain on `sessions[n].interactiveNamedIds`
    /// but go with the session at teardown. This top-level field is
    /// the last-values-standing for post-mortem observation.
    #[serde(default)]
    pub last_interactive_named_ids: Vec<String>,
}

/// Session state exposed to SDK consumers via the `X-Sim-Health`
/// response header on every runner response.
///
/// Purely additive — consumers that ignore the header are unaffected;
/// consumers that read it get `Degraded` / `Dead` / `Cycling`
/// transitions without polling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SimHealthWireState {
    /// All watched signals inside envelope.
    #[serde(rename = "healthy")]
    Healthy,
    /// At least one signal degraded (screenshot p95 slow, /health
    /// stale, etc.).
    #[serde(rename = "degraded")]
    Degraded,
    /// Runner is mid-cycle (supervisor auto-restart in progress).
    /// Callers should back off until the next `Healthy` transition.
    #[serde(rename = "cycling")]
    Cycling,
    /// Runner or a watched subprocess (SimRenderServer / xcodebuild)
    /// is gone. Callers should bail.
    #[serde(rename = "dead")]
    Dead,
}

impl SimHealthWireState {
    /// Parse a case-insensitive wire string; returns `None` on
    /// unknown values so unrecognized future states don't panic.
    pub fn from_header(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "healthy" => Some(Self::Healthy),
            "degraded" => Some(Self::Degraded),
            "cycling" => Some(Self::Cycling),
            "dead" => Some(Self::Dead),
            _ => None,
        }
    }

    /// Header string emitted on the runner side.
    pub fn as_header(&self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Cycling => "cycling",
            Self::Dead => "dead",
        }
    }
}

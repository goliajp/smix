//! smix-runner-client — HTTP IPC client to `swift-bridge/SmixRunnerCore`.
//!
//! Wire-level 1:1 compatibility with the Swift side — any route shape /
//! query param / response body shape change must be done in lockstep with
//! `swift-bridge/Sources/SmixRunnerCore`.
//!
//! # Routes
//!
//! - `GET /health` — connectivity probe (memoized via [`HttpRunnerClient::ensure_reachable`])
//! - `GET /tree?include=` — full a11y tree dump (returns [`A11yNode`])
//! - `GET /system-popups?include=` — list of [`SystemPopup`]
//! - `POST /tap {selector, mode, include?}` — selector → element tap
//! - `POST /tap-at-norm-coord {nx, ny}` — Apple native event chain coord tap
//! - `POST /find {selector, include?}` — boolean existence check
//! - `POST /fill {selector, text, include?}` — fill text into input
//! - `POST /clear {selector, include?}` — clear input
//! - `POST /press-key {key}` — press named key (Return/Tab/etc.)
//! - `POST /scroll {selector, direction, include?}` — scroll-until-visible
//! - `POST /swipe-once {direction}` — single swipe gesture (no probe loop)
//! - `POST /pinch-at-norm-coord {cx, cy, fromSpan, toSpan, durationMs, pan*}` — two-finger pinch
//! - `POST /drag-at-norm-coord {fromNx, fromNy, toNx, toNy, holdMs, durationMs, releaseMs}` — press, hold, move, rest, lift
//! - `POST /mouse-at-norm-coord {kind, nx?, ny?, toNx?, toNy?, dxDp?, dyDp?, wheel?, ctrl?}` — a mouse pointer over a point, off the app, a right click, a wheel turn or a drag (Android)
//! - `POST /window-size {package?, widthDp, heightDp}` — an app's desktop window resized, and its size read back (Android)
//! - `POST /press-key-combo {key, ctrl?, shift?, alt?, meta?}` — a key pressed with modifiers held (Android)
//! - `POST /window-bounds {package?}` — where an app's desktop window sits, in px, and the display's size (Android)
//! - `POST /foreground {bundleId}` — bring app to foreground
//! - `POST /hide-keyboard` — take the keyboard down: its Return or Done key,
//!   a drag of the focused field's scroll view into it, a touch on an empty
//!   spot above it
//! - `POST /back` — back gesture
//! - `POST /record/start` — begin recording AX notifications
//! - `GET /record/poll` — drain recorded events
//! - `POST /record/stop` — stop recording, drain final events
//!
//! Design invariant: no raw URL / sleep / xpath surface is ever exposed.
//! All operations go through the typed methods below.

#![doc(html_root_url = "https://docs.smix.dev/smix-runner-client")]

mod acts;
mod response_body;
use response_body::classify_error_body;
pub use response_body::error_body;
mod response_headers;
pub use acts::{
    TapTarget, coordinate_space_refused, target_covered_before_touch, target_gone_before_touch,
    target_moved_before_touch,
};
pub use response_headers::AimChecks;
mod combo;
mod device;
pub use device::{Turn, TurnAnswer};
mod drag;
mod hide_keyboard;
mod hittable;
mod input_text;
pub use input_text::input_text_fits;
mod keyboard_state;
pub use keyboard_state::{Focus, FocusedElement, HardwareKeyboard, KeyboardDevice, KeyboardState};
mod mouse;
mod paced_fill;
pub mod typed_answer;
mod window;
pub use paced_fill::{FILL_PACE, ReadBounds, clear_budget, paced_fill_budget};
pub use window::{Earlier, Resized};
mod get;
pub mod identity;
mod pinch;
mod popups;
mod port_owner;
pub mod route_limits;
mod screen_read;
mod soft_cycle;
pub use soft_cycle::{CyclePlan, SoftCycleProbe, soft_cycle_plan};
mod unanswered;
pub use unanswered::{NEVER_ANSWERED, NO_ANSWER_NEXT, recorded_and_unanswered};
mod liveness;
mod perception;
mod transport_error;
use liveness::*;
pub use perception::*;
pub use transport_error::*;
mod client {
    mod clear_text;
    mod config;
    mod input;
    mod post;
    pub(crate) use post::PerRequest;
    mod record;
    pub(crate) mod scroll;
    mod session;
    pub use session::AppLaunched;
    mod touch;
    mod transport;
}

pub use client::AppLaunched;

type SharedError = Arc<dyn std::error::Error + Send + Sync>;

/// A deferred check supplied by the caller. Its result explains a refusal.
pub type PortOwnerCheck = for<'a> fn(
    &'a reqwest::Client,
    &'a str,
    Option<&'a str>,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Option<SharedError>> + Send + 'a>,
>;

/// Asked before each request; an error keeps the request from being sent.
pub type ReachCheck = Arc<dyn Fn() -> Result<(), SharedError> + Send + Sync>;

struct MayReach(Option<ReachCheck>);

impl std::fmt::Debug for MayReach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "asked"
        } else {
            "not asked"
        })
    }
}

use serde::{Deserialize, Serialize};
use smix_input::{KeyName, SwipeDirection};
use smix_screen::A11yNode;
use smix_selector::Selector;
use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering};
use std::time::Duration;

/// How long a request may take unless it says otherwise.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
use thiserror::Error;

/// Per-request context carried across the wire via the
/// `App-Bundle-Id` and `App-Activate` HTTP headers. Client sets
/// these via `HttpRunnerClient::with_target_bundle_id` /
/// `with_auto_activate`, or per-call by cloning the client with a
/// modified context. The runner side reads them into
/// `SmixRunnerServer.currentContext` (task-local) and passes to
/// `resolveApp()` in every app-touching handler.
///
/// The two-field split is intentional: `bundle_id` is "which app do I
/// want to talk to", `activate` is "should we bring it foreground first".
#[derive(Clone, Debug, Default)]
pub struct RequestContext {
    pub bundle_id: Option<String>,
    pub activate: bool,
}

/// `POST /tap` returned `404 / not_found` — element matched no node.
/// Mirrors TS `TapNotFoundError`.
#[derive(Debug, Error)]
#[error("tap not_found for selector {selector_json}: {body}")]
pub struct TapNotFoundError {
    pub selector_json: String,
    pub body: String,
}

/// `POST /scroll` returned `200 / matched:false / swipes:N` — scroll
/// exhausted N swipes without surfacing the target. Mirrors TS
/// `RunnerScrollNotMatched`.
#[derive(Debug, Error)]
#[error("scroll not_matched after {swipes} swipes for selector {selector_json}")]
pub struct RunnerScrollNotMatched {
    pub selector_json: String,
    pub swipes: u32,
}

/// `POST /swipe-once` returned `200 / ok:false / vanished_during_swipe`.
/// Mirrors TS `RunnerSwipeOnceFailure`.
#[derive(Debug, Error)]
#[error("swipeOnce failed: {detail}")]
pub struct RunnerSwipeOnceFailure {
    pub detail: String,
}

/// Normalized OCR bounding box returned by
/// [`HttpRunnerClient::find_text_by_ocr`]. Coordinates are normalized to
/// `[0, 1]` in UIKit coord space (top-left origin, y-down). Apple Vision's
/// native bbox is bottom-left origin + y-up — the swift handler converts
/// before returning so all consumers see UIKit coords.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrFrame {
    /// Top-left x in `[0, 1]`.
    pub nx: f64,
    /// Top-left y in `[0, 1]`.
    pub ny: f64,
    /// Width in `[0, 1]`.
    pub w: f64,
    /// Height in `[0, 1]`.
    pub h: f64,
}

impl OcrFrame {
    /// Center x in `[0, 1]`.
    #[must_use]
    pub fn mid_x(&self) -> f64 {
        self.nx + self.w * 0.5
    }
    /// Center y in `[0, 1]`.
    #[must_use]
    pub fn mid_y(&self) -> f64 {
        self.ny + self.h * 0.5
    }
}

// -------------------- Wire types ----------------------------------------
//
// Wire types live in the smix-runner-wire stone. The HTTP client
// (this crate) re-exports them so existing consumers don't break.
// Anyone needing the wire shapes without the reqwest+tokio HTTP impl
// should depend on smix-runner-wire directly.

pub use smix_runner_wire::{
    BroughtIntoView, DiagnosticDumpResponse, FindRequest, FindResponse, HealthProcessInfo,
    HealthResponse, HealthTestHostInfo, IncludeScope, KeyboardStages, PressResult,
    RecordEventsResponse, RecordedEvent, RunnerIncludeOpts, RunnerKeyboardResult,
    SessionAppLifecycleRequest, SessionAppLifecycleResponse, SessionCloseAllResponse,
    SessionCloseRequest, SessionCloseResponse, SessionListResponse, SessionOpenRequest,
    SessionOpenResponse, SessionRelaunchAppRequest, SessionRelaunchAppResponse,
    SessionRenewActivationRequest, SessionRenewActivationResponse, SessionSummary,
    SimHealthWireState, SubprocessRecord as WireSubprocessRecord, SystemPopup,
    SystemPopupActionRequest, SystemPopupActionResponse, SystemPopupButton, SystemPopupsResponse,
    TapAtCoordResult, TapAtNormCoordRequest, TapByIdAnswer, TapMode, TapRequest, TapResult,
    TapStages,
};

// -------------------- Transport retry constants -------------------------

/// Total transport attempts (1 initial + 2 retries) for transient reqwest
/// connection errors. See `send_with_retry` doc.
const TRANSPORT_MAX_ATTEMPTS: u32 = 3;

/// Whether a request is harmless to receive twice.
///
/// By method rather than by route: every GET reads, and a POST is taken to
/// act. A few POSTs only ask (`/find`, `/session/list`) and lose their
/// second chance after a lost answer — the price of not keeping a second
/// list of which routes act, which would be the copy that goes stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Replay {
    /// Reading: asking again changes nothing on the device.
    Safe,
    /// Tapping, typing, pressing: a second copy is a second action.
    ActsOnDevice,
}

/// May a failed request be sent again?
///
/// A connection that was never made carried nothing, so anything may go
/// again. Once one was made, the runner may have the request and be
/// carrying it out, and only a request that is harmless twice may follow.
fn send_again(replay: Replay, never_connected: bool) -> bool {
    never_connected || replay == Replay::Safe
}
/// Backoff between transport retry attempts.
const TRANSPORT_BACKOFF_MS: u64 = 100;

// -------------------- Client --------------------------------------------

/// HTTP client to the swift-side SmixRunnerCore. Async (tokio-based).
/// Constructed once per Cell; `ensure_reachable` memoizes a successful
/// `/health` probe so subsequent calls don't re-probe.
/// A burst of one is an ordinary tap, and says so by leaving the field
/// off the wire entirely.
fn is_one(n: &u32) -> bool {
    *n == 1
}

#[derive(Debug)]
pub struct HttpRunnerClient {
    base: String,
    client: reqwest::Client,
    reachable: Arc<AtomicBool>,
    /// Set once any answer was read on this client, whatever its status.
    answered: Arc<AtomicBool>,
    /// Target bundle id, sent as `App-Bundle-Id` header on every
    /// request. `None` = client doesn't say; runner uses its
    /// boot-time default `app`.
    target_bundle_id: Option<String>,
    /// If `true`, sends `App-Activate: true` on every request so the
    /// runner calls `.activate()` on the resolved target before
    /// operating. Auto-recovers from cases where XCUITest's implicit
    /// app-under-test binds to the wrong foreground.
    auto_activate: bool,
    /// Sent as `Input-Dispatch-Mode` header on every request.
    /// `None` = no header sent (runner uses default).
    input_dispatch_mode: Option<InputDispatchMode>,
    /// Sent as `Session-Id` header on every request. Set by
    /// `Session::wrap` after `open_session()`. When present, the
    /// runner short-circuits its per-request `resolveApp()` and reuses
    /// the session's cached `XCUIApplication` binding — this is what
    /// eliminates the activation storm on long-running gates.
    session_id: Option<String>,
    /// The device the caller aimed at, when it named one. Compared
    /// against whoever actually holds the port, once, on first use.
    expected_device: Option<String>,
    /// Which authority to ask. `None` = do not ask, which is what every
    /// eager path uses because it has already judged before connecting.
    owner_probe: Option<PortOwnerCheck>,
    /// The refusal, or its absence, computed once.
    port_verdict: tokio::sync::OnceCell<Option<SharedError>>,
    /// Whether the device may still be reached.
    may_reach: MayReach,
    /// What the runner said it checks before a touch.
    aim_checks: Arc<std::sync::atomic::AtomicU8>,
    /// Rolling-window state for liveness observability. `None` when
    /// disabled (default). See [`Self::with_liveness_window`].
    liveness: Arc<std::sync::Mutex<Option<LivenessState>>>,
    /// Sim-side health monitor. `None` when disabled (default). See
    /// [`Self::with_sim_health`]. When present, `/health` outcomes
    /// feed `SimHealthMonitor::record_health_ok` / `_fail`, so a
    /// subscriber gets `Degraded` / `Dead` transitions without polling.
    sim_health: Option<smix_sim_health::SimHealthMonitor>,
    /// Session state atomic shared with the SDK Session.
    /// Updated on every response by parsing the `X-Sim-Health` header
    /// (values `healthy` | `degraded` | `cycling` | `dead`). Unknown /
    /// missing header leaves the state unchanged.
    session_state: Arc<std::sync::Mutex<Option<Arc<std::sync::atomic::AtomicU8>>>>,
    /// The app whose probe has answered present on this client, so a look
    /// can ask for its tree and the rest of the screen at once instead of
    /// first asking whether it is there. Forgotten the moment its tree
    /// cannot be had.
    probe_seen: Arc<std::sync::Mutex<Option<String>>>,
    /// Ask the probe's tree for `TouchDelegate` areas too, which costs the
    /// runner a second walk of the windows; off for flows.
    probe_touch_areas: bool,
    /// Port of the in-app `SmixWebViewBridge` that `webview_eval`
    /// reaches on iOS. Read once from `SMIX_WEBVIEW_BRIDGE_PORT` at
    /// construction; see [`with_webview_bridge_port`] to set it
    /// directly.
    ///
    /// [`with_webview_bridge_port`]: Self::with_webview_bridge_port
    webview_bridge_port: u16,
}

/// Port the iOS in-app webview bridge listens on when nothing says
/// otherwise.
pub const DEFAULT_WEBVIEW_BRIDGE_PORT: u16 = 28080;

/// Resolve the bridge port from a raw string, falling back to the
/// default when absent or unparseable.
///
/// Takes the value rather than reading the environment so it can be
/// tested without mutating process state — a suite that sets env vars
/// to exercise them cannot be run in parallel with itself.
///
/// Falling back rather than erroring matches `runner_port_from_env`,
/// which SMIX_RUNNER_PORT has always used. Same convention, stated
/// rather than reinvented.
#[must_use]
pub fn webview_bridge_port_from(raw: Option<&str>) -> u16 {
    raw.and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(DEFAULT_WEBVIEW_BRIDGE_PORT)
}

/// The bridge endpoint for a given port.
///
/// The host stays 127.0.0.1: the simulator shares the host loopback,
/// which is why this route can reach an in-app server at all. That is a
/// decision on record, not an oversight to parameterise.
#[must_use]
pub fn webview_bridge_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/eval")
}

/// Input dispatch mode for the `Input-Dispatch-Mode` header. Both runners
/// read it on the routes that type, and answer 400 to a value they do not
/// know rather than typing some other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputDispatchMode {
    /// a11y-anchored dispatch (default; XCUIElement.typeText).
    A11y,
    /// Send the characters only as key events; a named field is still
    /// looked for first. On iOS the keys are then sent even when the tree
    /// does not show the focus in it, which covers a React Native hidden
    /// input the tree cannot report as focused.
    KeyEvents,
}

impl InputDispatchMode {
    fn header_value(self) -> &'static str {
        match self {
            InputDispatchMode::A11y => "a11y",
            InputDispatchMode::KeyEvents => "key-events",
        }
    }
}

/// 200-with-`{"ok":bool}` envelope shared by the act routes: absent `ok`
/// passes, as older shapes had none; `false` is a refusal the caller must see.
#[derive(Deserialize)]
struct OkEnvelope {
    #[serde(default)]
    ok: Option<bool>,
    /// The route's own name for this refusal, when it has one. Absent on
    /// the routes that only ever said yes or no, which stay unchanged.
    #[serde(default)]
    error: Option<String>,
    /// What the route observed while refusing.
    #[serde(default)]
    saw: Option<String>,
}

/// A touch's answer: whether it went in, and what it was delivered to.
///
/// The Android double tap and long press answered `{ok}` only, so the
/// host could say nothing about where they landed. They now carry the
/// same chain a tap does.
#[derive(Deserialize)]
struct Landed {
    #[serde(default)]
    ok: Option<bool>,
    #[serde(flatten)]
    result: TapAtCoordResult,
}

impl Landed {
    fn into_result(self, route: &str) -> Result<TapAtCoordResult, RunnerTransportError> {
        OkEnvelope {
            ok: self.ok,
            error: None,
            saw: None,
        }
        .require_ok(route)?;
        Ok(self.result)
    }
}

impl OkEnvelope {
    fn require_ok(self, endpoint: &str) -> Result<(), RunnerTransportError> {
        if self.ok == Some(false) {
            // A body that names its refusal keeps the name. One that does
            // not reads exactly as it did — inventing a name for it would
            // be a sentence with no evidence behind it.
            if let Some(kind) = self.error {
                return Err(RunnerTransportError::RefusedNaming {
                    endpoint: endpoint.to_string(),
                    kind,
                    saw: self.saw.unwrap_or_else(|| "no detail given".to_string()),
                });
            }
            return Err(RunnerTransportError::refused(endpoint));
        }
        Ok(())
    }
}

/// What `GET /display` answers.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    /// Screen width in pixels.
    pub width: u32,
    /// Screen height in pixels.
    pub height: u32,
    /// How many pixels make one device-independent point.
    pub pixels_per_point: f64,
}

/// `{ "events": [ <IRAction JSON>, ... ] }` — the Android `/record/stop` body,
/// read as raw [`serde_json::Value`]s so `kind` / `selector` survive intact
/// for the record -> generate glue. Hoisted to module scope so the test below
/// locks the exact shape [`HttpRunnerClient::stop_record_actions`] depends on.
#[derive(Deserialize)]
struct RecordStopEnvelope {
    #[serde(default)]
    events: Vec<serde_json::Value>,
}

#[cfg(test)]
mod record_actions_tests;

/// The categories this client recognises, which must be the ones the
/// runner emits: one missing here arrives with no `category`. The test
/// below reads the Swift enum, so this copy cannot go stale silently.
pub const KNOWN_UNAVAILABLE_CATEGORIES: &[&str] = &[
    "crashed-during-init",
    "alive-but-tree-empty",
    "alive-but-tree-stale",
    "driver-disconnected",
    "not-running",
    "in-background",
    "unknown",
];

#[cfg(test)]
mod unavailable_category_tests;

#[cfg(test)]
mod clear_text_verdict_tests;

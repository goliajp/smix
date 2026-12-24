#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! smix-runner-wire — pure wire types for the SmixRunnerCore HTTP IPC.
//!
//! Stone, zero project coupling beyond the smix-screen / smix-selector
//! upstream types it embeds (those are themselves stones).
//!
//! Pairs with [`smix-runner-client`](https://docs.rs/smix-runner-client)
//! which provides the reqwest+tokio HTTP client; this crate is just the
//! types so a consumer can:
//!
//! - Drive their own HTTP client (sync or async, custom transport)
//! - Hand-roll a server side serving the same wire contract
//! - Pin the wire-shape contract independently of the client implementation
//!
//! # Route surface
//!
//! 18 wire endpoints (see the `smix-runner-client` crate for the
//! corresponding method names):
//!
//! - `GET /health` — bare 200/non-200
//! - `GET /tree?include=…` → [`smix_screen::A11yNode`]
//! - `GET /system-popups?include=…` → `Vec<`[`SystemPopup`]`>`
//! - `POST /system-popup-action` `{popupId, buttonId}` → [`SystemPopupActionResponse`]
//! - `POST /tap` → [`TapResult`]
//! - `POST /tap-at-norm-coord` `{nx, ny}` → [`TapAtCoordResult`]
//! - `POST /find` `{selector}` → `{exists}` or `{ok}`
//! - `POST /fill` `{selector, text}` → [`RunnerKeyboardResult`]
//! - `POST /clear` `{selector}` → [`RunnerKeyboardResult`]
//! - `POST /press-key` `{key}` → [`RunnerKeyboardResult`]
//! - `POST /swipe-once` `{direction}` → `{ok}`
//! - `POST /scroll-screen` `{direction, fromNx, fromNy, toNx, toNy}` → `{ok}`
//! - `POST /pinch-at-norm-coord` `{cx, cy, fromSpan, toSpan, durationMs, panDx?, panDy?, panMs?, runUp?}` → `{ok, fingers}`
//! - `POST /drag-at-norm-coord` `{fromNx, fromNy, toNx, toNy, holdMs, durationMs, releaseMs}` → `{ok}`
//! - `POST /mouse-at-norm-coord` `{kind, nx?, ny?, toNx?, toNy?, dxDp?, dyDp?, wheel?, ctrl?}` → `{ok, kind, injected}` (Android)
//! - `POST /window-size` `{package?, widthDp, heightDp}` → `{ok, widthDp, heightDp, package}` (Android)
//! - `POST /press-key-combo` `{key, ctrl?, shift?, alt?, meta?}` → `{ok, key, keyCode}` (Android)
//! - `POST /window-bounds` `{package?}` → `{ok, package, left, top, right, bottom, displayWidth, displayHeight}` (Android)
//! - `GET /windows` → [`Windows`] (Android)
//! - `POST /foreground` `{bundleId}` → `{ok}`
//! - `POST /hide-keyboard` → `{ok}`
//! - `POST /back` → `{ok}`
//! - `POST /record/start` → `{ok}`
//! - `GET /record/poll` → `{events: [`[`RecordedEvent`]`]}`
//! - `POST /record/stop` → `{events: [`[`RecordedEvent`]`]}`

#![doc(html_root_url = "https://docs.smix.dev/smix-runner-wire")]

/// The port an iOS runner listens on when nothing names another.
pub const DEFAULT_IOS_RUNNER_PORT: u16 = 22087;

/// The port an Android runner listens on when nothing names another.
pub const DEFAULT_ANDROID_RUNNER_PORT: u16 = 28080;

use serde::{Deserialize, Serialize};
use smix_selector::Selector;
use thiserror::Error;

pub mod bring_up;
mod tap;
pub use tap::{
    BroughtIntoView, DrawnElement, HitChainEntry, PressResult, TapAtCoordResult, TapByIdAnswer,
    TapByIdFailed, TapByIdSeen, TreeReader,
};
mod diagnostic;
mod popups;
mod read_outcome;
mod schema;
mod session;
mod touch;
pub mod typed;
pub mod windows;
pub use diagnostic::*;
pub use popups::*;
pub use read_outcome::{LAST_READS, READ, READ_OUTCOME, ReadOutcome, ReadValue};
pub use schema::*;
pub use session::*;
pub use touch::*;
pub use windows::{Window, Windows};

// -------------------- Errors --------------------------------------------

/// Transport-level failure variants exposed by the HTTP client. The
/// concrete `reqwest::Error` source lives in `smix-runner-client`; the
/// wire stone exposes only the discriminator + endpoint context so
/// non-HTTP transports can reuse the variants.
#[derive(Debug, Error)]
pub enum RunnerTransportErrorKind {
    /// Network / transport-layer fetch error (timeout, DNS, TLS, etc.).
    #[error("runner {endpoint} fetch failed")]
    FetchFailed {
        /// Endpoint path that failed (e.g. `"/tap"`).
        endpoint: String,
    },
    /// Runner returned non-2xx HTTP status.
    #[error("runner {endpoint} returned status {status}: {body}")]
    NonSuccessStatus {
        /// Endpoint path that returned the error.
        endpoint: String,
        /// HTTP status code.
        status: u16,
        /// Raw response body (may be truncated).
        body: String,
    },
    /// Runner returned a body that wasn't valid JSON.
    #[error("runner {endpoint} returned non-JSON body")]
    NonJsonBody {
        /// Endpoint path that returned a non-JSON body.
        endpoint: String,
    },
    /// Runner returned valid JSON but it didn't match the expected schema.
    #[error("runner {endpoint} returned malformed body: {detail}")]
    MalformedBody {
        /// Endpoint path that returned the malformed body.
        endpoint: String,
        /// Schema-mismatch detail (serde error message).
        detail: String,
    },
    /// Runner is unreachable (refused / closed / not listening).
    #[error("runner {endpoint} unreachable: {message}")]
    Unreachable {
        /// Endpoint path attempted.
        endpoint: String,
        /// Reason (e.g. "connection refused").
        message: String,
    },
}

// -------------------- Common wire types ---------------------------------

/// `include` scope query param shared by `/tree` / `/tap` / `/fill` /
/// `/clear` / `/find` / `/scroll` / `/system-popups`. URL-only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerIncludeOpts {
    /// Optional include scope (e.g. system-popups → `AllWindows`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<IncludeScope>,
}

/// `include` scope literal — currently only `all-windows` (system popups
/// pierce the app frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IncludeScope {
    /// Include all windows (system popups, alerts) above the app frame.
    AllWindows,
}

impl IncludeScope {
    /// kebab-case wire string used in the query parameter value.
    pub fn query_value(self) -> &'static str {
        match self {
            IncludeScope::AllWindows => "all-windows",
        }
    }
}

// -------------------- /tap wire shape -----------------------------------

/// `POST /tap` mode discriminator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TapMode {
    /// Runner returns only the matched frame; host normalizes + injects
    /// via `/tap-at-norm-coord`. This is the default.
    Resolve,
    /// Runner resolves AND taps (legacy host-HID-based path).
    ResolveAndTap,
    /// Runner resolves selector then synthesizes the touch event via the
    /// XCTRunnerDaemonSession daemonProxy. This bypasses the XCUIElement
    /// gesture recognizer chain so RN Pressable `RCTTouchHandler`
    /// UIGestureRecognizer receives the touch and fires the JS-thread
    /// `onPress` callback reliably.
    DaemonProxySynthesize,
}

/// A rectangle as the runner reports it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge, in the space whose rectangle this is.
    pub x: f64,
    /// Top edge, same space.
    pub y: f64,
    /// Width. Compared against the other rectangle's, which is how a
    /// landscape screen described by a portrait frame shows up.
    pub w: f64,
    /// Height.
    pub h: f64,
}

/// The two coordinate spaces a tap passes through, and the orientation
/// the synthesised event is stamped with.
///
/// `GET /coordinate-space`. Reported together because separately they
/// are three unremarkable numbers: the defect they exist to expose is
/// the relationship between them — a point computed against the app's
/// frame and then read in whatever space the event is stamped with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinateSpace {
    /// What a normalised offset is multiplied by to get a point.
    pub app_frame: Rect,
    /// What `/tree` describes the screen as.
    pub snapshot_root_frame: Rect,
    /// What the device says it is rotated to. A simulator that has
    /// never been rotated answers `unknown`, and an app can be laid out
    /// landscape while this stays `portrait` — so it is reported, not
    /// used as the verdict.
    pub device_orientation: String,
    /// The orientation stamped on the synthesised event, which decides
    /// which space the point above is read in.
    pub event_record_orientation: String,
    /// The runner's own verdict on whether the point will be read in
    /// the space it was computed in.
    pub spaces_agree: bool,
}

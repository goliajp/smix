//! smix-sdk — user-facing public surface for the smix Rust library.
//!
//! Wraps [`SimctlDriver`] + [`SimctlClient`] + [`HttpRunnerClient`] with
//! an ergonomic Rust API.
//!
//! ```no_run
//! use smix_sdk::{App, text};
//! use std::time::Duration;
//!
//! # async fn demo() -> Result<(), smix_sdk::ExpectationFailure> {
//! let udid = std::env::var("SMIX_UDID").expect("SMIX_UDID env var required");
//! let app = App::connect_to_runner(22087, Some(&udid)).await?;
//! app.launch("com.example.app").await?;
//! app.wait_for(&text("Login"), Duration::from_secs(5)).await?;
//! app.tap(&text("Login")).await?;
//! app.fill(&text("Email"), "user@example.com").await?;
//! app.press_key(smix_sdk::KeyName::Return).await?;
//! # Ok(())
//! # }
//! ```

#![doc(html_root_url = "https://docs.smix.dev/smix-sdk")]

/// Visual regression perceptual hash (dhash 64-bit). Crate-internal:
/// `compute_dhash_masked` + `hamming_distance` back the public
/// `App::assert_screenshot`, not part of the SDK surface.
mod device_parts;
mod drag;
mod launch_env;
mod stop_before_launch;
pub use launch_env::LaunchAppOptions;
pub(crate) mod png_gray;
mod point_touch;
mod runner_port;
pub use runner_port::runner_port_for;
pub mod screenshot_compare;
pub(crate) mod screenshot_hash;
/// Smaller copies of a screenshot, for a caller that cannot take the full one.
pub mod screenshot_shrink;
pub use screenshot_compare::{CropTo, ScreenshotCheck, ScreenshotCompare, crop_to, crop_to_window};
pub use screenshot_hash::ScreenMask;

/// Frame-to-frame stillness, backing `waitForAnimationToEnd`.
pub mod quiescence;

pub mod issued_ledger;

mod keyboard_note;
mod set_text;
pub use issued_ledger::{IssuedAction, IssuedKind, IssuedLedger};
pub use keyboard_note::keyboard_minimized_note;

// DeviceControl trait + cross-platform Permission enum + iOS impl.
// Two-trait architecture pair with smix-driver::Driver.
pub mod device_control;
mod failure_of_device;
mod permission_name;
pub use failure_of_device::simctl_to_failure;
pub mod devicectl_device;
pub mod ios_device;
pub mod leased;
pub mod user_state;
pub use device_control::{DeviceControl, Permission};
pub use ios_device::IosDeviceControl;

// Android DeviceControl impl backed by smix-adb.
mod android_animations;
pub mod android_device;
pub mod android_fcm;
pub mod android_notifications;
mod android_permission;
pub mod android_push;
mod android_refusal;
mod android_words;
mod great_circle;
mod ios_permission;
pub use android_device::{
    ANDROID_ANIMATION_SCALES, AndroidDeviceControl, android_serial_is_emulator,
    animation_settings_verified, parse_resolved_activity,
};

pub mod capsule;
pub use capsule::{
    CapsuleReconciliation, DEFAULT_RECONCILE_WINDOW_MS, FOCUS_CHANGE_RAW_CODE, reconcile,
};

mod absence;
mod launch_fresh_plan;
mod screenshot_assert;
mod session;
mod tap_capture;
pub use absence::*;
pub use launch_fresh_plan::*;
pub use screenshot_assert::*;
pub use session::*;
pub use tap_capture::*;
mod app {
    mod connect;
    mod device;
    mod gesture;
    mod lifecycle;
    mod read;
    mod touch;
    mod wait;
}

use std::time::Duration;

/// Unix epoch in milliseconds — used by the issued-action ledger timestamps.
fn now_ms() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64
}

/// Travel of one swipe gesture, in viewport-normalized units.
const SWIPE_AMPLITUDE: f64 = 0.4;

/// Endpoint of a one-gesture swipe starting at `start`.
///
/// `direction` is the navigation convention shared by the iOS and Kotlin
/// runners (`Down` advances the content downward, so the finger travels
/// upward), not the finger-travel convention. Clamped because an anchor
/// near an edge would otherwise land the endpoint outside the viewport,
/// which the runners reject.
fn swipe_endpoint(start: (f64, f64), direction: SwipeDirection) -> (f64, f64) {
    let (dx, dy) = match direction {
        SwipeDirection::Down => (0.0, -SWIPE_AMPLITUDE),
        SwipeDirection::Up => (0.0, SWIPE_AMPLITUDE),
        SwipeDirection::Left => (-SWIPE_AMPLITUDE, 0.0),
        SwipeDirection::Right => (SWIPE_AMPLITUDE, 0.0),
    };
    (
        (start.0 + dx).clamp(0.0, 1.0),
        (start.1 + dy).clamp(0.0, 1.0),
    )
}

// -- re-exports for downstream user convenience ------------------------

/// What a scroll-until-visible asks of its target; part of [`ScrollUntil`].
pub use smix_driver::Reach;
pub use smix_driver::ScreenAtTouch;
/// Which device a runner port actually reaches — the check that
/// stands between `--device` and acting on somebody else's machine.
pub use smix_driver::port_owner;
pub use smix_driver::{
    ActOutcome, ActVerdict, AndroidDriver, HitElement, HttpRunnerClient, IncludeScope, OcrFrame,
    RunnerTransportError, ScrollUntil, SimctlDriver, SystemPopup, TapMode,
};
pub use smix_error::{FailureCode, edit_distance, mask_secret, similarity};
pub use smix_input::{KeyName, SwipeDirection};
pub use smix_screen::{
    A11yNode, Bounds, ElementSummary, Movement, Rect, Role, ScreenDescription, bounds_moved,
    collect_visible_summaries, is_visible_enough, masked, rect_in_points, screen_facts,
    shown_fraction, summarize_node, visible_area,
};
pub use smix_selector::{
    AnchorBox, IndexModifiers, Modifiers, Pattern, Selector, True, describe_selector, match_text,
    match_text_compiled,
};
pub use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, build_suggestions};
pub use smix_simctl::posture::Posture;
pub use smix_simctl::surface_capture::CapturedFrame;
pub use smix_simctl::{
    Appearance, DeviceControlError, LaunchResult, SimctlClient, SimctlPermission,
};

/// Maestro `setOrientation: <variant>` literal enum.
/// `landscape` yaml alias normalizes to `LandscapeLeft` at the parser
/// layer (same as maestro default). 1:1 mirrors `smix_driver::Orientation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaestroOrientation {
    /// Standard upright portrait.
    Portrait,
    /// Upside-down portrait.
    PortraitUpsideDown,
    /// Landscape with home indicator to the right (the default for
    /// `landscape` alias).
    LandscapeLeft,
    /// Landscape with home indicator to the left.
    LandscapeRight,
}

impl MaestroOrientation {
    /// 1:1 forward into the driver-level [`smix_driver::Orientation`].
    pub fn to_driver(self) -> smix_driver::Orientation {
        match self {
            Self::Portrait => smix_driver::Orientation::Portrait,
            Self::PortraitUpsideDown => smix_driver::Orientation::PortraitUpsideDown,
            Self::LandscapeLeft => smix_driver::Orientation::LandscapeLeft,
            Self::LandscapeRight => smix_driver::Orientation::LandscapeRight,
        }
    }
}

/// Maestro yaml `permissions:` action — controls iOS privacy state per bundle.
/// Maestro yaml parity:
/// - `Grant`  ↔ maestro yaml `"allow"` ↔ simctl `privacy grant`
/// - `Revoke` ↔ maestro yaml `"deny"`  ↔ simctl `privacy revoke`
/// - `Reset`  ↔ maestro yaml `"unset"` ↔ simctl `privacy reset`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionAction {
    Grant,
    Revoke,
    Reset,
}

/// Completion-signal wait strategy for the
/// `resetAppData` verb (URL-scheme JS-wipe). The runtime executor
/// (smix-adapter-maestro) is responsible for interpreting these
/// variants; smix-sdk owns the type so the adapter's `Step` and the
/// runtime's dispatch stay in agreement.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetAppDataWaitFor {
    /// Regex against the external metro log. Requires the CLI has
    /// been given `--metro-log <path>` so the runtime holds a
    /// `smix_metro_log::MetroLogTail` subscribed to the file.
    LogLinePattern(String),
    /// Sleep the given milliseconds after firing the URL, then
    /// return. Best-effort fallback for the no-metro-log case.
    Sleep(u64),
}

// -------------------- selector helpers (ergonomic factories) --------

/// `text("Login")` shortcut. Mirrors TS `{ text: 'Login' }` shorthand.
#[must_use]
pub fn text<S: Into<String>>(s: S) -> Selector {
    Selector::Text {
        text: Pattern::text(s),
        modifiers: Modifiers::default(),
    }
}

/// `text_regex("^Lo")` shortcut.
#[must_use]
pub fn text_regex<S: Into<String>>(p: S) -> Selector {
    Selector::Text {
        text: Pattern::regex(p),
        modifiers: Modifiers::default(),
    }
}

/// `id("btn-x")` shortcut.
#[must_use]
pub fn id<S: Into<String>>(s: S) -> Selector {
    Selector::Id {
        id: s.into(),
        modifiers: Modifiers::default(),
    }
}

/// `label("Settings")` shortcut.
#[must_use]
pub fn label<S: Into<String>>(s: S) -> Selector {
    Selector::Label {
        label: s.into(),
        modifiers: Modifiers::default(),
    }
}

/// `role(Role::Button)` shortcut.
#[must_use]
pub fn role(r: Role) -> Selector {
    Selector::Role {
        role: r,
        name: None,
        modifiers: Modifiers::default(),
    }
}

/// `role_named(Role::Button, "Submit")` shortcut.
#[must_use]
pub fn role_named<S: Into<String>>(r: Role, name: S) -> Selector {
    Selector::Role {
        role: r,
        name: Some(Pattern::text(name)),
        modifiers: Modifiers::default(),
    }
}

/// `focused()` shortcut.
#[must_use]
pub fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

// -------------------- App ------------------------------------------------

pub struct App {
    /// Sense+act trait stored as `Box<dyn>` for cross-platform
    /// dispatch. iOS impl = `IosDriver`; Android impl = `AndroidDriver`.
    driver: Box<dyn smix_driver::Driver>,
    /// Sim/host control trait stored as `Box<dyn>` for cross-platform
    /// dispatch. iOS impl = `IosDeviceControl`; Android impl =
    /// `AndroidDeviceControl`.
    device: Box<dyn DeviceControl>,
    udid: Option<String>,
    /// Capsule SDK issued-action ledger. Each `tap` / `tap_with_mode` /
    /// `fill` / `tap_at_coord` records an entry before the driver call,
    /// which is reconciled against EventRecorder 1018 focus-change events.
    /// Capacity LRU 1024.
    ledger: IssuedLedger,
    /// v2 break #3: `assert_screenshot` strict-mode override, injected by
    /// the CLI from `.smix/config.yaml switches.assertScreenshotNoAutorecord`.
    /// `Some` wins; `None` (non-CLI callers) falls back to the
    /// `SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD` env read.
    assert_screenshot_strict: Option<bool>,
    /// v2 break #3: `launch_fresh` force-reinstall override, injected by
    /// the CLI from `.smix/config.yaml switches.launchFreshForceReinstall`.
    /// `Some` wins; `None` falls back to the
    /// `SMIX_LAUNCH_FRESH_FORCE_REINSTALL` env read.
    launch_fresh_force_reinstall: Option<bool>,
    /// Set while this `App` holds the device's lease, so a second process
    /// cannot run a destructive command against a device this session is
    /// driving.
    ///
    /// Opt-in: an `App` without one behaves exactly as before. Making it
    /// mandatory would break every published caller, which is a
    /// major-version change rather than something to slip into a minor.
    /// What it buys today is that smix's own front doors — the CLI and
    /// the MCP server — announce their sessions, and so refuse to run
    /// over each other.
    lease: Option<LeaseHold>,
}

/// Proof that an `App` holds a device's lease, and what it needs to give
/// it back.
///
/// Deliberately holds no borrow of the device control: an `App` that
/// borrowed from its own field would be a self-referential struct. The
/// admission check happens once, at [`App::hold_device_lease`]; this is
/// the receipt.
#[derive(Debug, Clone)]
struct LeaseHold {
    lease_dir: smix_lease::store::LeaseDir,
    device_id: String,
}

/// How far past the requested hold to keep capturing.
///
/// Resolving the element runs before the touch goes down (measured at
/// 320-450ms on an M-series simulator), so a window sized to the hold
/// alone would stop capturing before the press began. Frames past
/// lift-up come back labelled `Outside`, which costs one screenshot and
/// tells the reader the hold was too short.
const CAPTURE_OVERRUN_MS: u64 = 600;

/// Cap on frames per press, so a long hold does not fill a directory.
const MAX_PRESS_FRAMES: usize = 8;

/// One frame taken during a press, with where it sits relative to it.
#[derive(Clone, Debug)]
pub struct PressFrame {
    /// When the capture ran, on the host clock.
    pub span: smix_driver::CaptureSpan,
    /// Whether the touch was provably down for the whole capture.
    pub placement: smix_driver::FramePlacement,
    /// PNG bytes.
    pub png: Vec<u8>,
}

/// A press and the frames taken alongside it.
#[derive(Clone, Debug)]
pub struct PressCapture {
    /// When the touch was held, on the host clock.
    pub timing: smix_driver::PressTiming,
    /// Frames in capture order.
    pub frames: Vec<PressFrame>,
    /// Why capturing stopped before the window closed, when a capture
    /// failed. The frames taken before it are still in `frames`.
    pub capture_stopped: Option<String>,
}

impl PressCapture {
    /// Frames the touch was provably down for.
    pub fn during_press(&self) -> impl Iterator<Item = &PressFrame> {
        self.frames
            .iter()
            .filter(|f| f.placement == smix_driver::FramePlacement::DuringPress)
    }
}

/// A frame taken right after a tap, and how it was taken.
///
/// `via` and `gap_ms` are here because the consumer who asked for this
/// was measuring against a UI that lives three seconds: a combined call
/// is only worth anything if it can say how late the frame is, and which
/// path took it. Neither is a promise in a document; both are numbers
/// this call reports about itself.
#[derive(Debug, Clone)]
pub struct CapturedAfterTap {
    /// The frame, as PNG bytes.
    pub png: Vec<u8>,
    /// Which route took the picture: `"runner"` (XCUIScreen, inside the
    /// same process that tapped) or `"device-tooling"` (adb / simctl).
    pub via: &'static str,
    /// Milliseconds between the tap call returning and the frame landing.
    pub gap_ms: u64,
}

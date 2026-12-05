use super::*;

/// Explicit tap-dispatch override for `tapOn: { dispatch: … }`.
///
/// The default tap path (host-resolve → IOHID native-event synthesize)
/// fires SwiftUI `onTap` and RN Pressable `onPress` reliably. Two
/// runtime-specific cases need a different mechanism, and WHICH taps
/// need it is knowledge only the test author has (per the smix
/// three-layer model the capability lives in core; the decision is the
/// caller's):
///
/// - `xcui` — `XCUIElement.tap()` anchored dispatch. SwiftUI
///   `.sheet` / `.alert` / `.confirmationDialog` / `.fullScreenCover`
///   dismiss BINDINGS don't fire from coord-based taps on iOS 17+;
///   the element-anchored path is the only one that flips the binding.
///   Requires an `id:` selector (the runner resolves by identifier).
/// - `daemonProxy` — XCTRunnerDaemonSession synthesize.
///   Bypasses the XCUIElement gesture-recognizer chain so RN
///   `RCTTouchHandler` receives the raw touch; use when a Pressable
///   swallows the default path on an older RN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TapDispatch {
    /// `XCUIElement.tap()` anchored dispatch (requires `id:` selector).
    Xcui,
    /// XCTRunnerDaemonSession touch synthesize.
    DaemonProxy,
}

/// Where a `mouseDrag` ends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum MouseDragTo {
    /// On this element's centre.
    Element(Selector),
    /// This far from where it started, in dp: x right, y down.
    ByDp((f64, f64)),
}

/// Sub-field of [`Step::ExpectSignals`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalMatch {
    /// Regex to match against the log line message.
    pub regex: String,
    /// Optional log-level constraint (debug/info/warn/error/log). None = any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
}

/// Sliding-window spec for `expect.signal` / `expect.signals` verbs.
/// Selects the segment of the metro log tail that a signal search
/// scans against. Mirrors `smix_metro_log::Window` at the yaml level;
/// the runtime translates `SinceStep` to `Window::SinceMs` using the
/// tail's ms cursor captured at each step-end.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignalWindow {
    /// Everything since the tail was constructed (runner boot).
    SinceRun,
    /// After step N ended.
    SinceStep {
        /// 1-indexed step number.
        since_step: usize,
    },
    /// Trailing N ms window.
    LastMs {
        /// Milliseconds prior to now.
        last_ms: u64,
    },
}

#[allow(clippy::derivable_impls)]
impl Default for SignalWindow {
    fn default() -> Self {
        SignalWindow::SinceRun
    }
}

/// Ordering semantics for [`Step::ExpectSignals`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignalOrderKind {
    /// Every signal must be matched at some point in the window;
    /// order in the yaml is documentation-only.
    Any,
    /// Signals must appear in the exact listed sequence.
    Strict,
}

#[allow(clippy::derivable_impls)]
impl Default for SignalOrderKind {
    fn default() -> Self {
        SignalOrderKind::Any
    }
}

/// The bar an `assertScreenshot` is held to, and so which comparison
/// runs.
///
/// Two comparisons because they measure two different things: a 64-bit
/// perceptual hash (smix's, tolerant of anti-aliasing and encoder noise,
/// blind to small moves) and maestro's share of matching pixels (sees a
/// small move, counts every anti-aliased edge). Neither is a setting of
/// the other, so a flow names one.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenshotThreshold {
    /// `threshold:` — the most differing hash bits allowed; `None` is the
    /// default of 5.
    Hash(Option<u32>),
    /// `thresholdPercentage:` — the least share (0..=100) of pixels that
    /// must match, as written: it may carry `${…}`, evaluated when the step
    /// runs, as maestro does.
    Percentage(String),
}

/// The keys a condition mapping (`runFlow.when`, `repeat.while`) may
/// carry. maestro's `YamlCondition` has these five plus `optional`, which
/// never reaches its `Condition` (`YamlFluentCommand.toCondition`), so
/// smix refuses it rather than accept a key that does nothing.
pub const CONDITION_KEYS: &[&str] = &["platform", "visible", "notVisible", "true", "label"];

/// The keys `scrollUntilVisible:` takes: maestro's
/// `YamlScrollUntilVisible` less `speed` and `waitToSettleTimeoutMs`,
/// which smix refuses by name — its single swipe is a fixed gesture on
/// both runners, with no duration to set and no settle wait to tune.
pub const SCROLL_UNTIL_VISIBLE_KEYS: &[&str] = &[
    "element",
    "direction",
    "timeout",
    "visibilityPercentage",
    "centerElement",
    "label",
    "optional",
];

pub(crate) fn is_default_until(u: &smix_driver::ScrollUntil) -> bool {
    *u == smix_driver::ScrollUntil::default()
}

/// [`smix_driver::ScrollUntil`] in the words a flow uses for it:
/// `visibilityPercentage` (1–100), `centerElement`, `timeout` in
/// milliseconds.
/// Where a [`Step::Pinch`] is centred.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum PinchAt {
    /// The centre of the element's box.
    Over(Selector),
    /// A point as shares of the screen (0..1) — the coordinate form, for a
    /// screen with nothing nameable at the place to pinch.
    Point((f64, f64)),
}

/// A precondition, as maestro's `when:` / `repeat.while:` spell it. Every
/// present field must hold (AND); the runtime checks them in maestro's
/// order — platform, `true`, visible, notVisible — and stops at the first
/// that does not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowCondition {
    /// `platform:` — the device platform the block is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<ConditionPlatform>,
    /// `visible:` — holds when the selector is on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<Selector>,
    /// `notVisible:` — holds when the selector is not on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_visible: Option<Selector>,
    /// `true:` — a template (`${…}` expanded at check time) whose result
    /// maestro reads as false when blank, `false`, `undefined`, `null` or
    /// a zero number, and as true otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// `label:` — what reports call the condition instead of its checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `when.platform` values. maestro's `Platform.fromString` compares
/// ignoring case, and so does the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionPlatform {
    /// `Android`.
    Android,
    /// `iOS`.
    Ios,
    /// `Web` — smix drives no web platform, so this never holds.
    Web,
}

impl ConditionPlatform {
    /// Whether a device of platform `p` is this one. `Web` never is:
    /// smix drives no browser.
    pub fn matches(self, p: smix_driver::Platform) -> bool {
        matches!(
            (self, p),
            (Self::Android, smix_driver::Platform::Android)
                | (Self::Ios, smix_driver::Platform::Ios)
        )
    }

    /// maestro's spelling.
    pub fn name(self) -> &'static str {
        match self {
            Self::Android => "Android",
            Self::Ios => "iOS",
            Self::Web => "Web",
        }
    }

    /// maestro's spelling of a device platform.
    pub fn name_of(p: smix_driver::Platform) -> &'static str {
        match p {
            smix_driver::Platform::Android => Self::Android.name(),
            smix_driver::Platform::Ios => Self::Ios.name(),
        }
    }
}

/// `label:` and `optional:` on a block (`runFlow`, `repeat`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockOptions {
    /// Name reports use for the block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A failure inside the block is reported as a skip and the flow
    /// continues.
    #[serde(default)]
    pub optional: bool,
}

impl BlockOptions {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// serde default for [`Step::ExtendedWaitUntil::expect_visible`] —
/// a yaml shape with neither arm named means the `visible:` arm.
pub(crate) fn default_expect_visible() -> bool {
    true
}

/// serde default for [`Step::LaunchApp::stop_app`] — maestro yaml
/// defaults `stopApp` to true (kill + launch path).
pub(crate) fn default_stop_app() -> bool {
    true
}

/// maestro yaml `permissions:` action literal.
/// `Allow` → simctl `grant`, `Deny` → simctl `revoke`, `Unset` → simctl `reset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaestroPermissionAction {
    /// maestro yaml `"allow"` — grant the permission.
    Allow,
    /// maestro yaml `"deny"` — revoke the permission.
    Deny,
    /// maestro yaml `"unset"` — reset the permission to "not determined".
    Unset,
}

impl MaestroPermissionAction {
    /// Translate to the SDK's typed enum (1:1 forward).
    pub fn to_sdk(self) -> smix_sdk::PermissionAction {
        match self {
            Self::Allow => smix_sdk::PermissionAction::Grant,
            Self::Deny => smix_sdk::PermissionAction::Revoke,
            Self::Unset => smix_sdk::PermissionAction::Reset,
        }
    }
}

/// A parsed maestro YAML flow — a sequence of [`Step`]s plus an `appId`
/// header.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    /// `appId:` top-level key from the yaml header. iOS literal bundle id
    /// or Android package name. Empty when only [`Self::app`] (logical
    /// cross-platform key) was provided — caller resolves via
    /// [`apps_config::AppsConfig`] before dispatch.
    pub app_id: String,
    /// `app:` top-level yaml key (cross-platform logical name, e.g.
    /// `app: demoApp`). Resolved at runtime via `smix-apps.yaml` → the
    /// platform-specific bundle id. None when the yaml only uses the
    /// legacy `appId:` literal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Android launch activity, resolved from `smix-apps.yaml`.
    ///
    /// Not a yaml key: there is nowhere in a flow to write it, because
    /// it is a property of the app rather than of the run. It arrives
    /// here from [`apps_config::resolve_app_into_flow`] and travels on
    /// to the launch options, which is the whole journey it never used
    /// to make — it was read, defaulted, and dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_activity: Option<String>,
    /// Ordered step list.
    pub steps: Vec<Step>,
}

/// Adapter parse / dispatch errors.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// YAML deserialization failed.
    #[error("yaml deserialize: {0}")]
    Yaml(#[from] serde_norway::Error),
    /// I/O failure while reading a referenced flow file.
    #[error("io: {0}")]
    Io(String),
    /// Required yaml field missing.
    #[error("missing required field: {0}")]
    MissingField(String),
    /// Invalid yaml value shape.
    #[error("invalid {field}: {reason}")]
    InvalidValue {
        /// Field path or command name where the failure occurred.
        field: String,
        /// Human-readable reason.
        reason: String,
    },
    /// Unsupported command (not in the supported maestro yaml subset).
    #[error("unsupported command: {0}")]
    UnsupportedCommand(String),
    /// runFlow cycle detected. `path` is the absolute path that closes
    /// the cycle; `stack` is the full traversal stack (root → ... → path).
    #[error("runFlow cycle detected at {path:?} (stack: {stack:?})")]
    RunFlowCycle {
        /// Absolute path of the file that re-entered the in-progress stack.
        path: PathBuf,
        /// Full traversal stack including the re-entered file at the end.
        stack: Vec<PathBuf>,
    },
}

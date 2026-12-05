use crate::*;

/// Arguments for [`Step::TakeScreenshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TakeScreenshotArgs {
    /// Optional output file name relative to cwd. None = discard bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Annotations composed onto the PNG before write. Empty =
    /// plain screenshot. Selector-relative positions resolve
    /// against the a11y tree fetched at capture time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<AnnotationSpec>,
    /// `cropOn`: keep only this element's region — how maestro makes
    /// the baseline a cropped `assertScreenshot` compares against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_on: Option<Selector>,
    /// `window: true`: keep only the app's desktop window, its caption
    /// bar included (Android desktop windows; refused elsewhere).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window: bool,
}

/// Arguments for [`Step::StartRecording`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StartRecordingArgs {
    /// Output mp4 path (relative or absolute).
    pub path: String,
}

/// Arguments for [`Step::ExpectSignal`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpectSignalArgs {
    /// Regex to match against the log line message.
    pub regex: String,
    /// Optional log-level constraint (debug/info/warn/error/log).
    /// None = any level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// Timeout in milliseconds.
    pub timeout_ms: u64,
    /// Window shape. `SinceRun` (default), `SinceStep(n)`, or
    /// `LastMs(ms)`.
    #[serde(default)]
    pub window: SignalWindow,
}

/// Arguments for [`Step::ExpectSignals`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpectSignalsArgs {
    /// Ordered list of signal matchers.
    pub signals: Vec<SignalMatch>,
    /// Ordering semantics: `strict` (in-list order) or `any`.
    #[serde(default)]
    pub order: SignalOrderKind,
    /// Timeout in milliseconds for all matchers.
    pub timeout_ms: u64,
    /// Window over which to look.
    #[serde(default)]
    pub window: SignalWindow,
}

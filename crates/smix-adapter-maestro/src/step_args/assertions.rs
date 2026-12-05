use crate::*;

/// Arguments for [`Step::WaitForAnimationToEnd`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaitForAnimationToEndArgs {
    /// How long to wait for the screen to stop moving, in
    /// milliseconds — a ceiling, not a duration. The step returns as
    /// soon as the screen is still.
    ///
    /// All three yaml forms land here: bare
    /// (`- waitForAnimationToEnd`) → 400 ms, maestro's default;
    /// numeric (`- waitForAnimationToEnd: 500`); and maestro's
    /// mapping form (`- waitForAnimationToEnd: { timeout: 5000 }`).
    pub ceiling_ms: u64,
}

/// Arguments for [`Step::ExtendedWaitUntil`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtendedWaitUntilArgs {
    /// Selector that must match the expected visibility state.
    pub selector: Selector,
    /// Timeout in milliseconds.
    pub timeout_ms: u64,
    /// `true` ⇒ wait_for (visible); `false` ⇒ wait_for_not_visible.
    #[serde(default = "default_expect_visible")]
    pub expect_visible: bool,
}

/// Arguments for [`Step::AssertVisible`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertVisibleArgs {
    /// Selector to verify.
    pub selector: Selector,
}

/// Arguments for [`Step::AssertNotVisible`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertNotVisibleArgs {
    /// Selector that must NOT be visible.
    pub selector: Selector,
}

/// Arguments for [`Step::AssertTrue`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertTrueArgs {
    /// Raw expression source, verbatim.
    pub expr: String,
}

/// Arguments for [`Step::AssertVideo`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertVideoArgs {
    /// The element whose box is watched.
    pub selector: Selector,
    /// `assertVideoPlaying` when true.
    pub playing: bool,
    /// How long to watch.
    pub within_ms: u64,
}

/// Arguments for [`Step::AssertScreenshot`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertScreenshotArgs {
    /// Baseline PNG path relative to the flow's base_dir.
    pub path: String,
    /// Which comparison, and its bar: `threshold` (the dhash hamming
    /// cap) or `thresholdPercentage` (maestro's share of matching
    /// pixels). A flow names at most one; naming neither is the hash
    /// with its default cap of 5.
    pub threshold: ScreenshotThreshold,
    /// `mask` regions (0..1 shares of the compared image) left out of
    /// the comparison. Empty for the scalar form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mask: Vec<MaskRegion>,
    /// `cropOn`: compare only this element's region. The baseline is
    /// then a cropped image too — `takeScreenshot` with the same
    /// `cropOn` makes one, and a missing baseline is recorded cropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_on: Option<Selector>,
}

/// Arguments for [`Step::RememberBounds`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RememberBoundsArgs {
    /// What to measure.
    pub selector: Selector,
    /// The name `assertBoundsUnchanged.was` refers to.
    pub name: String,
}

/// Arguments for [`Step::AssertBoundsUnchanged`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertBoundsUnchangedArgs {
    /// What to measure now.
    pub selector: Selector,
    /// The name a `rememberBounds` stored.
    pub was: String,
    /// Allowed movement per edge, in device-independent pixels.
    pub within_dp: f64,
}

/// Arguments for [`Step::NeverVisible`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NeverVisibleArgs {
    /// What must not appear.
    pub selector: Selector,
    /// The steps the watch spans.
    pub during: Vec<Step>,
    /// `label` / `optional`, read as a `runFlow` block reads them.
    #[serde(default)]
    pub opts: BlockOptions,
}

/// Arguments for [`Step::Stays`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaysArgs {
    /// What must hold.
    pub condition: Condition,
    /// How long it is watched.
    pub span: Span,
    /// `label` / `optional`, as on a block.
    #[serde(default)]
    pub opts: BlockOptions,
}

/// Arguments for [`Step::ExtendedWaitUntilShown`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtendedWaitUntilShownArgs {
    /// The element and its bound.
    pub shown: Shown,
    /// Timeout in milliseconds.
    pub timeout_ms: u64,
}

/// Arguments for [`Step::AssertCondition`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssertConditionArgs {
    /// The condition, in plain language.
    pub condition: String,
}

/// Arguments for [`Step::ExtractWithAI`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtractWithAIArgs {
    /// Key the extracted object lands under in `output.*`.
    pub into: String,
    /// Field names to read off the screen.
    pub fields: Vec<String>,
}

//! Runtime adapter mapping [`Step`] → smix-sdk [`App`] calls.
//!
//! [`Adapter::run`] walks a parsed [`Flow`] and dispatches each step to an
//! [`AppLike`] surface: a blanket impl forwards to [`smix_sdk::App`] 1:1
//! (`#[async_trait]`, so it stays object-safe), and tests substitute a mock
//! that records the calls.
//!
//! - `LaunchApp { clear_state | clear_keychain }` wipes via
//!   `App::launch_fresh`, with the bundle path from
//!   `SMIX_APP_PATH_<NORMALIZED_BUNDLE>` (`com.example.app` →
//!   `SMIX_APP_PATH_COM_EXAMPLE_APP`); without it, terminate + launch and a
//!   warning.
//! - `TapOn { optional: true }` and [`Step::Optional`] turn a miss into `Skipped`.
//! - A subflow with an unsupported command is skipped with a warning;
//!   other parse errors propagate as [`RunError::Parse`].

use crate::{Flow, FlowCondition, ParseError, Step, parse_flow_file};

/// Safety valve for `repeat.while: <expr>` loops. The output store is
/// read-only during a flow, so an expression-driven repeat whose
/// condition never changes would run forever. Hitting this cap
/// surfaces an explicit DriverError naming the condition expression.
const MAX_REPEAT_ITERATIONS: u32 = 1000;
use async_trait::async_trait;
use smix_driver::ScreenAtTouch;
use smix_sdk::{
    App, ExpectationFailure, FailureCode, FailureInit, KeyName, LaunchAppOptions, Pattern,
    PermissionAction, Selector, SwipeDirection, TargetLook, Untouched, WhyUntouched,
    device_control::Permission,
};

/// Whether an id is one of smix's own fixture modal dismiss buttons
/// (`v2-*` prefix, dismiss suffix), which `Step::TapOn` routes through
/// [`App::tap_xcui`]. Back-compat for smix's own e2e yamls only; anything
/// else says `tapOn: { id: …, dispatch: xcui }`, and this is not extended.
fn is_swiftui_modal_dismiss_id(id: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "v2-modal-sheet-",
        "v2-modal-alert-",
        "v2-modal-action-",
        "v2-modal-fullscreen-",
    ];
    const SUFFIXES: &[&str] = &[
        "-dismiss-btn",
        "-ok-btn",
        "-cancel-btn",
        "-a-btn", // confirmationDialog Choice A
    ];
    PREFIXES.iter().any(|p| id.starts_with(p)) && SUFFIXES.iter().any(|s| id.ends_with(s))
}

/// SwiftUI tab-bar id classifier. Returns true when the accessibility
/// id matches the fixture tab-bar button namespace (`v2-tab-<area>`,
/// set in `V2RootScreen.swift::tabBar`). `Step::TapOn` routes
/// matching selectors through [`App::tap_xcui`] (swift `/tap-by-id` →
/// XCUIElement.tap with implicit scrollToVisible) so the tab can be
/// tapped even when the tab bar wraps into a ScrollView. maestro
/// CLI's `tapOn id:` is static (no auto-scroll), so this routing keeps
/// the adapter strictly ahead of maestro on the tab-navigation path.
///
/// Deliberately scoped to the SwiftUI tab namespace only:
/// XCUIElement.tap does NOT fire `onPress` on an RN Pressable, and
/// widening this predicate would silently break RN taps.
fn is_swiftui_navigation_or_tab_id(id: &str) -> bool {
    id.starts_with("v2-tab-")
}

#[cfg(test)]
mod modal_dismiss_id_tests {
    use super::{is_swiftui_modal_dismiss_id, is_swiftui_navigation_or_tab_id};

    #[test]
    fn matches_v2_modal_dismiss_ids() {
        assert!(is_swiftui_modal_dismiss_id("v2-modal-sheet-dismiss-btn"));
        assert!(is_swiftui_modal_dismiss_id("v2-modal-alert-ok-btn"));
        assert!(is_swiftui_modal_dismiss_id("v2-modal-action-a-btn"));
        assert!(is_swiftui_modal_dismiss_id(
            "v2-modal-fullscreen-dismiss-btn"
        ));
    }

    #[test]
    fn rejects_non_modal_dismiss_ids() {
        assert!(!is_swiftui_modal_dismiss_id("v2-form-submit-btn"));
        assert!(!is_swiftui_modal_dismiss_id("v2-modal-open-sheet-btn"));
        assert!(!is_swiftui_modal_dismiss_id("v2-modal-sheet-other-label"));
        assert!(!is_swiftui_modal_dismiss_id("some-random-id"));
    }

    #[test]
    fn matches_v2_tab_ids() {
        assert!(is_swiftui_navigation_or_tab_id("v2-tab-home"));
        assert!(is_swiftui_navigation_or_tab_id("v2-tab-deeplink"));
        assert!(is_swiftui_navigation_or_tab_id("v2-tab-modal"));
        assert!(is_swiftui_navigation_or_tab_id("v2-tab-share"));
    }

    #[test]
    fn rejects_non_tab_ids() {
        assert!(!is_swiftui_navigation_or_tab_id("v2-form-submit-btn"));
        assert!(!is_swiftui_navigation_or_tab_id(
            "v2-modal-sheet-dismiss-btn"
        ));
        assert!(!is_swiftui_navigation_or_tab_id("v2-jump-btn"));
        assert!(!is_swiftui_navigation_or_tab_id("v2-list-row-0"));
        assert!(!is_swiftui_navigation_or_tab_id("tab-home"));
    }
}
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Look up `SMIX_APP_PATH_<NORMALIZED_BUNDLE>` for the clear-state
/// wipe wire. Normalization: `.` → `_`, ASCII uppercase. Example:
/// `com.example.app` → `SMIX_APP_PATH_COM_EXAMPLE_APP`. Returns `None`
/// when the env var is unset or empty, signalling graceful fallback to
/// the non-clear path in
/// [`App::launch_fresh`](smix_sdk::App::launch_fresh).
fn launch_fresh_app_path_from_env(bundle_id: &str) -> Option<String> {
    let normalized = bundle_id.replace('.', "_").to_ascii_uppercase();
    let key = format!("SMIX_APP_PATH_{normalized}");
    std::env::var(&key).ok().filter(|s| !s.is_empty())
}

// AppLike trait + blanket impl for smix_sdk::App

mod absent;
mod bounds;
mod environment;
mod expressions;
mod fallback_report;
mod never_visible;
mod not_visible;
mod refused;
mod stays;
mod typed_into_mask;
mod untouched;
pub use untouched::UntouchedTarget;
mod video;

mod adapter;
mod app_like;
mod app_read;
mod classes;
mod diagnostic_secret;
mod report;
mod run_loop;
mod sdk_app;
mod steps;
pub use app_like::*;
pub(crate) use classes::*;
use refused::{cannot, no_place_gesture};
pub use report::*;

// Adapter — dispatch state

/// Stateful step dispatcher. Holds a borrow of the [`AppLike`] surface
/// plus the current base directory for resolving relative `runFlow`
/// paths. `last_bundle` is updated by [`Step::LaunchApp`] and consumed
/// by [`Step::StopApp`].
pub struct Adapter<'a, A: AppLike + ?Sized> {
    app: &'a A,
    base_dir: PathBuf,
    last_bundle: Option<String>,
    run_stack: Vec<PathBuf>,
    /// Yaml flow-level `output` store, used by the expression
    /// engine (`${output.x}` template + `assertTrue` evaluation).
    /// Seeded from the flow and then written only by
    /// [`Step::ExtractWithAI`], which is the one verb that reads values
    /// off the screen into it; defaults to an empty map.
    output: std::collections::BTreeMap<String, crate::ExprValue>,
    /// Boxes `rememberBounds` kept, by name, in device-independent pixels.
    /// Beside `output` rather than in it: a box is four numbers to
    /// compare, and `output` holds what a template can print.
    remembered_bounds: std::collections::BTreeMap<String, smix_sdk::Rect>,
    /// Every secret this run has typed. A failure, a step record and a
    /// saved tree lose them all before they are written, because a value
    /// typed in one step can surface in another: a keyboard's suggestion
    /// strip showed the last piece of a typed password.
    secrets: Vec<String>,
    /// The warnings a run gives once however often their cause comes back.
    said_once: Vec<String>,
    /// Every warning of the run in order, a subflow's too: a run that fails
    /// has no report to hold them, and a passing run's lists its own steps'.
    warned: Vec<String>,
    /// Where a name never set has been said: the subflow file (`None` for the
    /// flow itself), the numbered step's place in its list, the key and the
    /// name. A step run again has a new number and the same place.
    said_never_set: std::collections::BTreeSet<(Option<PathBuf>, usize, String, String)>,
    /// What `setEnvironment` changed; see `environment`.
    environment: environment::EnvState,
    /// Env store used by the expression engine for bare `${NAME}`
    /// lookup. Populated from CLI `--env KEY=VAL` (repeatable) + the
    /// inherited process env as fallback. Enables yaml with
    /// `${E2E_EMAIL}` / `${IMAP_PASSWORD}` interpolation.
    env: std::collections::BTreeMap<String, String>,
    /// Per-step debug artifact directory. When Some, `run_steps`
    /// writes `<dir>/step-<N>-<verb>.json` after every step (both
    /// success and skipped) and, when a step fails,
    /// `<dir>/step-<N>-fail.png` (screenshot) + a failure record in
    /// the same json.
    debug_output: Option<PathBuf>,
    /// Accumulator for [`StepDebugRecord`] entries as
    /// steps execute. Populated only when `debug_output` is set.
    /// Kept on the adapter (not on `RunReport`) so a failed run still
    /// exposes the partial trace via [`Adapter::debug_records`].
    debug_records: Vec<StepDebugRecord>,
    /// Every step's time, kept whatever the output: the bottom entry is the
    /// flow's own steps, and each step running pushes one for the steps it
    /// runs in turn.
    timing: Vec<Vec<crate::StepTiming>>,
    /// Step index counter, monotonic per top-level `run()` call. Kept
    /// in Adapter (not thread-local, not a param) so recursive
    /// `run_steps_inner` from `repeat` / `retry` / `runFlow`-inline
    /// shares the same counter (inner-block steps still get unique
    /// file names).
    step_index: usize,
    /// The number of the step running now: a step inside a block has none of
    /// its own, so it is the block's, also after a subflow in that block
    /// counted steps of its own.
    running_step: usize,
    /// That step's place in the list it stands in, the same however often the
    /// list runs.
    running_at: usize,
    /// The run failed once its steps had all passed, putting settings back.
    failed_after_the_steps: bool,
    /// What the step running now read back, when a read-back failed it:
    /// set where the failure is made, taken when the step's time is kept.
    read_failed: Option<crate::timing::ReadFailed>,
    /// Last `-AppleLanguages` value seen in a `launchApp.arguments`
    /// step (e.g. "en" / "ja" / "es"). Used by [`Selector::LocalizedText`]
    /// desugar to pick the right per-locale text. Defaults to "en" when no
    /// launchApp arg has been parsed yet (or arg lacked `-AppleLanguages`).
    last_locale: String,
    /// Attached metro/expo log tail. When Some, the
    /// runtime dispatches [`Step::ExpectSignal`] / [`Step::ExpectSignals`]
    /// / [`Step::ExpectLogClean`] via [`smix_metro_log::MetroLogTail`].
    /// None → those verbs fail immediately with an actionable hint that
    /// names where a source is given.
    metro_tail: Option<smix_metro_log::MetroLogTail>,
    /// Step-end `ms_since_start` cursors. Populated at
    /// the end of each step execution; the [`SignalWindow::SinceStep`]
    /// yaml field maps to `Window::SinceMs(step_ms_cursors[n])`. Vec
    /// index N holds ms at end of step N (1-indexed to match run report
    /// step numbering).
    step_ms_cursors: Vec<u64>,
    /// Attached fixture registry. When Some, the
    /// runtime dispatches [`Step::Fixture`] by looking up the yaml
    /// `id:` in this registry. None → the verb fails with an
    /// actionable hint that names the flag.
    fixture_registry: Option<smix_fixture::FixtureRegistry>,
    /// The Android launch activity `resolve_app_into_flow` put on the
    /// flow, seeded in [`Self::run`] alongside `last_bundle`.
    launch_activity: Option<String>,
    /// The apps config the top-level flow's `app:` was resolved with.
    /// A subflow file read at run time names its app the same way and
    /// is resolved with it too.
    apps: Option<(crate::AppsConfig, smix_driver::Platform)>,
    /// When true, `write_step_debug`'s fail-PNG output
    /// stays raw (no annotation overlay). Opt-out via `smix run
    /// --no-fail-annotate`. Default false = annotate.
    no_fail_annotate: bool,
    /// How the AI-assertion verbs reach their judge. A seam as much as a
    /// setting: tests point `claude_bin` at a stub so a mock run never
    /// spends a real model call.
    ai_cfg: smix_ai_tier::AiTierConfig,
    /// What counts as a still screen for `waitForAnimationToEnd`. The
    /// defaults are reasoned rather than measured and want tuning against a
    /// real simulator.
    quiescence: smix_sdk::quiescence::QuiescenceParams,
    /// Where a step's warnings go as the step ends; stderr unless a test
    /// collects them.
    warn: std::sync::Arc<dyn Fn(&str) + Send + Sync>,
    /// How each `fallback:` chain the run walked ended, with the number of
    /// the step that walked it, in the order walked.
    chains_walked: Vec<(usize, smix_driver::chain::Ended)>,
    /// How long a `fallback:` chain is walked.
    chain_bound: Duration,
    /// Stops the run on a phone that is not registered any more.
    phone: std::sync::Arc<crate::phone_gate::PhoneGate>,
}

// Helper parsers

/// Map the maestro yaml `launchApp.permissions.<name>` string to a
/// typed [`Permission`]. Never guesses: an unknown permission name
/// raises [`ParseError::InvalidValue`] listing the full supported set
/// rather than silently no-op'ing.
fn parse_permission(name: &str) -> Result<Permission, ParseError> {
    // The spellings live on `Permission`, beside the enum they name.
    // They were written out a second time here until 10.2, and the two
    // lists had already drifted: `Permission` grew `storage` and
    // `post-notifications` and this one never heard of either, so a
    // flow could not ask for a permission the Android backend had
    // implemented.
    // Nothing narrows the set afterwards. It used to: the name was
    // resolved here and then put through `to_simctl`, which answers
    // `None` for anything iOS has no word for, so `storage` — a
    // permission the Android backend implements and tests — could not
    // be asked for from a flow on either platform. What a backend does
    // with a permission it has no use for is the backend's to say, and
    // both of them already say it.
    smix_sdk::device_control::Permission::from_name(name).map_err(|reason| {
        ParseError::InvalidValue {
            field: format!("launchApp.permissions.{}", name.trim()),
            reason,
        }
    })
}

fn parse_swipe_direction(s: &str) -> Result<SwipeDirection, RunError> {
    match s.trim().to_ascii_lowercase().as_str() {
        "up" => Ok(SwipeDirection::Up),
        "down" => Ok(SwipeDirection::Down),
        "left" => Ok(SwipeDirection::Left),
        "right" => Ok(SwipeDirection::Right),
        _ => Err(RunError::UnknownDirection(s.to_string())),
    }
}

/// Resolve `std/<name>.yaml` against the shipped
/// subflow catalogue. Priority:
///   1. `<base_dir>/std/<name>.yaml` (consumer override, wins)
///   2. `$SMIX_STD_SUBFLOWS/<name>.yaml`
///   3. `~/.local/share/smix/std/<name>.yaml` (install-local.sh target)
///   4. `<crate>/std/<name>.yaml` (source-tree default, for dev)
pub(crate) fn resolve_std_subflow(name: &str, base_dir: &Path) -> Option<PathBuf> {
    let file = name;
    let candidates = [
        base_dir.join("std").join(file),
        std::env::var_os("SMIX_STD_SUBFLOWS")
            .map(|p| PathBuf::from(p).join(file))
            .unwrap_or_default(),
        smix_lease::store::machine_root()
            .map(|r| r.join("std").join(file))
            .unwrap_or_default(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(|p| p.join("smix-cli/std").join(file))
            .unwrap_or_default(),
    ];
    candidates.into_iter().find(|c| c.exists())
}

/// `" \`label\`"` for a labelled block, empty otherwise.
fn label_suffix(opts: &crate::BlockOptions) -> String {
    opts.label
        .as_ref()
        .map(|l| format!(" `{l}`"))
        .unwrap_or_default()
}

/// A block's result under its `optional:`. An optional block that
/// failed on what it checked is reported as skipped with the failure's
/// own words, and the flow goes on; a failure that says nothing about
/// the block — the device or runner gone, the flow itself malformed —
/// fails the step either way.
fn block_outcome(
    verb: &str,
    opts: &crate::BlockOptions,
    result: Result<RunStepReport, RunError>,
) -> Result<RunStepReport, RunError> {
    match result {
        Err(RunError::Sdk(f)) if opts.optional && f.judges_the_screen() => {
            let target = f
                .selector
                .as_ref()
                .map(|sel| format!(" [{}]", smix_sdk::describe_selector(sel)))
                .unwrap_or_default();
            Ok(RunStepReport::Skipped {
                reason: format!(
                    "optional {verb}{} failed and was skipped: {}{target}",
                    label_suffix(opts),
                    f.message
                ),
                typed: f.typed,
                untouched: Vec::new(),
            })
        }
        other => other,
    }
}

/// What one look answered: seen, not seen, or that smix could not look.
///
/// A failure that judges the screen — the element is not there — is a
/// look that saw nothing. Any other failure is smix unable to look, and
/// it was being folded into "not seen": a `when: { visible }` whose
/// runner answered garbage skipped its block and the run went green, and
/// a wait spent its whole budget "missing" before reporting a timeout.
/// It goes up under its own code now.
fn was_seen(look: Result<bool, ExpectationFailure>) -> Result<bool, RunError> {
    match look {
        Ok(seen) => Ok(seen),
        Err(f) if f.judges_the_screen() => Ok(false),
        Err(f) => Err(RunError::Sdk(f)),
    }
}

/// [`was_seen`] for a read of the screen's text.
fn text_was_seen(
    look: Result<Option<smix_sdk::OcrFrame>, ExpectationFailure>,
) -> Result<bool, RunError> {
    was_seen(look.map(|frame| frame.is_some()))
}

/// Inside a wait, "not now" is one more look that saw nothing.
///
/// `CaptureBackpressure` is the capture path saying it will answer again
/// shortly; a wait with time left is exactly the caller that can take
/// that answer. Outside a wait there is no time left to spend on it, so
/// only the waits call this.
fn not_yet_is_unseen(look: Result<bool, RunError>) -> Result<bool, RunError> {
    match look {
        Err(RunError::Sdk(f)) if f.code == FailureCode::CaptureBackpressure => Ok(false),
        other => other,
    }
}

/// maestro's reading of an expanded `when.true:` (`Orchestra.kt`
/// `evaluateCondition`): false when blank, `false` in any case,
/// `undefined`, `null`, or a number equal to zero; true otherwise.
/// Deliberately not [`crate::ExprValue::is_truthy`], which reads the
/// string `"false"` as true.
pub(crate) fn script_condition_holds(expanded: &str) -> bool {
    let v = expanded.trim();
    !(v.is_empty()
        || v.eq_ignore_ascii_case("false")
        || v == "undefined"
        || v == "null"
        || v.parse::<f64>().is_ok_and(|n| n == 0.0))
}

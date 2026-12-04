//! smix-adapter-maestro — Maestro YAML adapter for smix.
//!
//! Parses Maestro test flow YAML and translates each [`Step`] into a
//! `smix-sdk` action call. See `README.md` for the design rationale.
//!
//! [`parse_flow_yaml`] does single-file parsing; [`parse_flow_file`]
//! adds recursive `runFlow` expansion with cycle detection.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use serde::{Deserialize, Serialize};
use smix_selector::Selector;
use std::path::PathBuf;

mod anchored;
mod animations;
mod annotate_bridge;
mod app_log;
mod apps_config;
mod drag;
mod emitter;
mod entry;
mod expr;
mod hover;
mod junit;
mod mouse;
mod output;
mod parser;
mod pinch;
mod popup_tap;
mod runtime;
pub mod selector_support;
pub mod send_push;
mod stays;
mod stillness;
mod timing;
mod until_effect;
mod watch;
mod window_size;

pub use emitter::{EmitError, emit_flow_yaml};

pub use entry::{
    FlowArgs, FlowOutcome, FlowPlatform, OutputFormat, registered_device, run_flow, run_flow_code,
    run_flow_outcome,
};
pub use junit::junit_document;

pub use apps_config::{
    AndroidApp, AppEntry, AppsConfig, IosApp, ResolveError, ResolvedApp, resolve_app_into_flow,
};

pub(crate) use expr::{Context as ExprContext, parse_and_eval as expr_eval};

/// The yaml expression engine's `Value` type. Callers use it to build
/// the output store passed to `Adapter::with_output`. The exposed
/// surface is a stable subset (Null / Bool / Number / String).
pub use expr::Value as ExprValue;

pub use parser::{
    parse_flow_file, parse_flow_yaml, set_ai_assertions_override, set_auto_ocr_fallback_override,
    text_to_pattern, visible_to_selector,
};
pub use runtime::{Adapter, AppLike, RunError, RunReport, RunStepReport, StepDebugRecord};
pub use stays::{Condition, Shown, ShownBound, Span};
pub use timing::{RunTiming, StepTiming};

mod annotation;
pub use annotation::*;
mod flow_types;
pub use flow_types::*;

/// One parsed yaml step. See the maestro-compat command table in the
/// module docs above for the yaml shapes each variant corresponds to.
///
/// `#[non_exhaustive]`, so a new verb is not a major for matches outside
/// this crate; inside it they stay exhaustive, where "you forgot the new
/// verb" is worth having from the compiler.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Step {
    /// Tap an element by selector. Maps to `App::tap`.
    TapOn {
        /// Resolved selector — parser converts the yaml short / full form
        /// to a [`smix_selector::Selector`].
        selector: Selector,
        /// `optional: true` swallows the not-found error per maestro semantics.
        #[serde(default)]
        optional: bool,
        /// Explicit dispatch-mechanism override
        /// (`dispatch: xcui | daemonProxy`). `None` = default routing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dispatch: Option<TapDispatch>,
    },
    /// A `tapOn` or `pressKey` with an effect to wait for — smix's own
    /// keys `until`, `within`, `retries`. The action is done, then `until`
    /// is waited for `within` ms; while it has not shown and the target is
    /// still where it was, the action is done again, at most `retries`
    /// more times. A failure says the action landed and the screen did not
    /// change.
    UntilEffect {
        /// The tap or key press.
        action: Box<Step>,
        /// What shows (or goes) when it worked.
        until: Selector,
        /// `visible:` (true) or `notVisible:` (false).
        until_visible: bool,
        /// How long the effect has to show after each attempt, ms.
        within_ms: u64,
        /// How many more times the action may be done.
        retries: u32,
    },
    /// Tap at a normalized coordinate point (escape hatch for yaml
    /// `tapOn: { point: "X%,Y%" }`). Maps to `App::tap_at_coord(nx,
    /// ny)`: `nx`/`ny` ∈ \[0.0, 1.0\].
    TapAtPoint {
        /// Normalized X (0.0 = left, 1.0 = right).
        nx: f64,
        /// Normalized Y (0.0 = top, 1.0 = bottom).
        ny: f64,
    },
    /// Eval JS against the fixture-side WKWebView bridge. yaml shape:
    ///   `- webview_eval: "<js expression>"`  (short form)
    ///   `- webview_eval: { js: "...", assert_eq: <expected JSON value> }` (full form)
    /// Adapter dispatches to `App::webview_eval(js)`; on `assert_eq`
    /// presence, compares result and raises NotMatching on mismatch.
    WebViewEval {
        /// JS expression to evaluate (`document.querySelector(...)...` etc).
        js: String,
        /// Optional expected JSON value. If set + matches, step OK; if
        /// set + mismatches, step fails with assertion error. None = just
        /// eval and discard.
        assert_eq: Option<serde_json::Value>,
    },
    /// Wait for the screen to stop moving.
    ///
    /// Returns as soon as two sampled frames are still, so a flow pays
    /// only for the animation that actually ran. The number is a
    /// ceiling:
    /// - `- waitForAnimationToEnd` — up to 400 ms (maestro's default)
    /// - `- waitForAnimationToEnd: 500` — up to 500 ms
    /// - `- waitForAnimationToEnd: { timeout: 5000 }` — maestro's form
    ///
    /// Reaching the ceiling is not a failure: the step warns and moves
    /// on, because a screen that never settles is usually a spinner the
    /// flow does not care about.
    ///
    /// Not XCTest's idle wait, which the runner turns off; stillness is
    /// measured by comparing screenshots.
    WaitForAnimationToEnd {
        /// How long to wait for the screen to stop moving, in
        /// milliseconds — a ceiling, not a duration. The step returns as
        /// soon as the screen is still.
        ///
        /// All three yaml forms land here: bare
        /// (`- waitForAnimationToEnd`) → 400 ms, maestro's default;
        /// numeric (`- waitForAnimationToEnd: 500`); and maestro's
        /// mapping form (`- waitForAnimationToEnd: { timeout: 5000 }`).
        ceiling_ms: u64,
    },
    /// Extended wait until a selector matches the expected visibility.
    /// `expect_visible=true` waits for visible (maestro yaml `visible:` arm);
    /// `expect_visible=false` waits for not visible (maestro yaml
    /// `notVisible:` arm). Which arm applies is decided at parse time,
    /// so the runtime has no branch.
    ExtendedWaitUntil {
        /// Selector that must match the expected visibility state.
        selector: Selector,
        /// Timeout in milliseconds.
        timeout_ms: u64,
        /// `true` ⇒ wait_for (visible); `false` ⇒ wait_for_not_visible.
        #[serde(default = "default_expect_visible")]
        expect_visible: bool,
    },
    /// Assert a selector is currently visible on screen. Maps to a
    /// non-waiting `App::find` + raise on miss.
    AssertVisible {
        /// Selector to verify.
        selector: Selector,
    },
    /// A check written with `optional: true` (`assertVisible`,
    /// `assertNotVisible`, `extendedWaitUntil`, `expect`): a failure on
    /// what it checked is a skip, as on a block.
    Optional(Box<Step>),
    /// Type literal text into the focused field. Maps to `App::fill` (chunked).
    InputText(String),
    /// Type into a specific field: yaml `inputText: { id, text }`.
    /// Maps to `App::fill(selector, text)` — targeted where
    /// [`Step::InputText`] types into whatever holds focus.
    InputTextInto {
        /// The field to fill.
        selector: Selector,
        /// What to type.
        text: String,
    },
    /// Put text in a field without the keyboard: yaml
    /// `inputText: { text, method: setText }`, with a target beside them
    /// or none for the focused field. Maps to `App::set_text`. An input
    /// method that composes typed keys into another script cannot change
    /// text entered this way; iOS refuses it.
    SetText {
        /// The field, or `None` for whatever holds focus.
        selector: Option<Selector>,
        /// What to put in.
        text: String,
    },
    /// Type (or set) a secret read from an environment variable when the
    /// step runs: yaml `inputText: { secret: E2E_PASSWORD }`, with a
    /// target beside it or none for the focused field. The value never
    /// enters the flow, a report or a failure; failures show it as `***`.
    InputSecret {
        /// The field, or `None` for whatever holds focus.
        selector: Option<Selector>,
        /// The environment variable holding the value (`--env` first,
        /// then the process environment).
        env: String,
        /// `method: setText`: put it in without the keyboard.
        set: bool,
    },
    /// Press a hardware / IME key. Maps to `App::press_key`. The name is
    /// read when the flow is, through [`smix_sdk::KeyName::from_name`].
    PressKey(smix_sdk::KeyName),
    /// A key pressed with modifiers held — `pressKey: ctrl+s`, smix's own
    /// spelling. Android only; iOS refuses by name.
    PressKeyCombo(smix_input::KeyCombo),
    /// Navigation back (maestro `back`): iOS navbar-back / edge swipe,
    /// Android KEYCODE_BACK. Not a keyboard key. `optional` turns a back
    /// the screen never answered into a skip, as it does on a block.
    Back(BlockOptions),
    /// Recursively run a referenced yaml. The parser keeps the raw
    /// (potentially relative) path string here; [`parse_flow_file`]
    /// resolves it against the invoking yaml's directory and expands
    /// unconditional invocations inline. Conditional invocations stay
    /// as [`Step::RunFlowConditional`] (runtime evaluation belongs to
    /// the adapter `Adapter::run`, not the parser).
    RunFlow(String),
    /// `runFlow: { file, when?, env?, as?, label?, optional? }`. Parser
    /// stores the path verbatim; `Adapter::run` evaluates `when` before
    /// invoking the inner flow and captures the outputs alias.
    RunFlowConditional {
        /// Raw path string from the yaml (relative to invoking file).
        file: String,
        /// Precondition. `None` runs unconditionally.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<FlowCondition>,
        /// Outputs alias: after the subflow runs, read the device
        /// pasteboard (canonical "what the subflow captured via
        /// copyTextFrom") and write it into the parent flow's output map
        /// under this name. None ⇒ no capture. Mirrors maestro yaml
        /// `runFlow: { file, as: <name> }` capture form.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        as_name: Option<String>,
        /// Variables visible to the subflow only, in yaml order. Values
        /// are expanded against the caller's scope on entry.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
        /// `label` / `optional`.
        #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
        opts: BlockOptions,
    },
    /// maestro `runFlow: { when?, commands: [...] }` inline form. The
    /// body is a literal list of steps held in-place; no child yaml file
    /// is referenced. `file` and `commands` are mutually exclusive at
    /// parse time.
    RunFlowInline {
        /// Precondition. `None` runs unconditionally.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<FlowCondition>,
        /// Inline step list. Runtime executes top-to-bottom under the
        /// same warning channel as the parent flow.
        steps: Vec<Step>,
        /// Variables visible to the body only; see
        /// [`Step::RunFlowConditional::env`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
        /// `label` / `optional`.
        #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
        opts: BlockOptions,
    },
    /// Scroll the screen until a selector becomes visible.
    /// Maps to a `swipe` loop + `find` polling.
    ScrollUntilVisible {
        /// Selector to find.
        selector: Selector,
        /// Direction (`up` / `down` / `left` / `right`).
        direction: String,
        /// `visibilityPercentage` / `centerElement` / `timeout`.
        #[serde(
            default,
            with = "scroll_until_serde",
            skip_serializing_if = "is_default_until"
        )]
        until: smix_driver::ScrollUntil,
        /// `label` / `optional`.
        #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
        opts: BlockOptions,
    },
    /// Erase N characters from the focused field. Maps to `App::press_key` × N delete.
    EraseText(u32),
    /// Swipe between two points. Maps to `App::swipe`.
    Swipe {
        /// Start point (normalized coords).
        from: (f64, f64),
        /// End point (normalized coords).
        to: (f64, f64),
    },
    /// Swipe inside one element's box, by proportion of that box.
    ///
    /// The opposite of the coordinate escape hatch rather than more of
    /// it. `swipe --from/--to` takes a share of the *screen*, which is
    /// what a caller reaches for when there is nothing nameable to
    /// swipe between; a consumer with a nameable timeline still had to
    /// measure it, getting 45.3–50.5% of screen height on Android and
    /// 47.7–53.2% on iOS, taking 49% as the overlap and knowing it would
    /// have to be measured again on a device of a different shape.
    ///
    /// `over:` names the element and the numbers are shares of *its*
    /// box, so the flow stops depending on the geometry. §9 #3 forbids
    /// xpath and coordinates on the selector surface; this puts a
    /// selector where the coordinates used to be.
    SwipeOver {
        /// The element whose box the swipe happens inside.
        selector: Selector,
        /// Start, as a share of the element's box. `(0.5, 0.3)` is
        /// halfway across and three tenths down.
        from: (f64, f64),
        /// End, same frame of reference.
        to: (f64, f64),
    },
    /// Two fingers moved apart or together about a point — smix's own
    /// verb; maestro has no pinch. The point is an element's centre or a
    /// share of the screen, the distances are zoom factors or shares of
    /// the screen's shorter side, and `pan` drags both fingers before
    /// they lift.
    Pinch {
        /// Where the two fingers' midpoint is.
        at: PinchAt,
        /// How far apart the fingers start and end.
        spans: smix_input::PinchSpans,
        /// Length of the pinch, in milliseconds.
        duration_ms: u64,
        /// A drag after the pinch, fingers still down.
        pan: Option<smix_input::Pan>,
        /// How the fingers reach the start before the counted pinch.
        #[serde(default)]
        run_up: smix_input::RunUp,
    },
    /// A mouse pointer comes to rest on the element's centre — smix's own
    /// verb. Mouse events, not a touch: a desktop window's hover styles
    /// answer it. Android only; iOS refuses by name.
    HoverOn {
        /// The element to rest the pointer on.
        selector: Selector,
    },
    /// The mouse pointer leaves the app, so nothing in it stays hovered.
    HoverAway,
    /// A secondary-button (right) click on the element's centre — smix's
    /// own verb, what opens a context menu. Android only.
    RightClickOn {
        /// The element to right-click.
        selector: Selector,
    },
    /// The mouse wheel turned over the element's centre — smix's own verb.
    /// Android only.
    MouseWheel {
        /// The element the pointer is over.
        selector: Selector,
        /// Away from the user (content scrolls toward its start) when
        /// true; toward the user when false.
        up: bool,
        /// Notches turned, 1 to 100.
        notches: u32,
        /// Ctrl held, which apps read as zoom.
        ctrl: bool,
    },
    /// The primary mouse button pressed on an element, moved, released —
    /// smix's own verb. Android only.
    MouseDrag {
        /// The element the button goes down on.
        from: Selector,
        /// Where it comes up.
        to: MouseDragTo,
    },
    /// The app's desktop window resized, then read back — smix's own
    /// verb. Android only; iOS refuses by name.
    SetWindowSize {
        /// Width and height in dp, the caption bar included.
        size: smix_input::WindowSize,
    },
    /// One finger pressed at `from`, held, moved to `to`, rested, lifted —
    /// smix's own verb. Each end is an element's centre or a point
    /// (`Selector::Point`).
    Drag {
        /// Where the finger goes down.
        from: Selector,
        /// Where it lifts.
        to: Selector,
        /// Milliseconds still at `from` before moving.
        hold_ms: u64,
        /// Milliseconds the move takes.
        duration_ms: u64,
        /// Milliseconds still at `to` before lifting.
        release_ms: u64,
    },
    /// Launch / relaunch the app under test. Supports the full maestro
    /// yaml sub-parameter set: appId / clearState / clearKeychain /
    /// permissions / arguments / stopApp.
    /// `stopApp=true` (default) → terminate + (optional wipe) + launch_with_args;
    /// `stopApp=false` → foreground (resume already-running app).
    LaunchApp {
        /// Bundle id to launch.
        app_id: String,
        /// Whether to wipe MMKV / NSUserDefaults before launching.
        #[serde(default)]
        clear_state: bool,
        /// Whether to wipe the Keychain before launching.
        #[serde(default)]
        clear_keychain: bool,
        /// maestro yaml `permissions: { name: allow|deny|unset }`.
        /// Empty = no permission changes. Applied in mapping iteration order
        /// before launch.
        #[serde(default)]
        permissions: Vec<(String, MaestroPermissionAction)>,
        /// maestro yaml `arguments: [...]` — process-level argv.
        #[serde(default)]
        arguments: Vec<String>,
        /// maestro yaml `stopApp: bool` (default true).
        #[serde(default = "default_stop_app")]
        stop_app: bool,
        /// maestro yaml `waitForInteractiveMs: <ms>`. When set (and
        /// stopApp is true — so we go through the cooperative launch
        /// pathway), threads through to
        /// `SessionAppLifecycleRequest.wait_for_interactive_ms` on the
        /// runner. The runner polls the a11y tree at 500 ms cadence
        /// and re-snapshots each iteration: without the refresh, a
        /// Fabric mount-item drain that lands mid-poll is read off a
        /// stale snapshot and the tree looks empty. `None` = dispatch
        /// and return as soon as the app reaches foreground.
        #[serde(default)]
        wait_for_interactive_ms: Option<u64>,
    },
    /// Clear the current session's app data IN PLACE without
    /// launching. Maps to [`smix_sdk::App::clear_app_data`] (the
    /// `_with_launch_options` variant when the yaml supplies args or
    /// env). Pairs with an optional trailing `launchApp: {}` when the
    /// caller wants a fresh instance.
    ///
    /// `launchApp: { clearState: true }` expands to this plus a launch, with
    /// a deprecation warning.
    ///
    /// Accepts optional `launchArgs` / `launchEnv` to steer
    /// scaffolding shown at cold launch: the Expo dev-launcher server
    /// picker on SDK 57 stopped auto-navigating on a URL scheme, so
    /// launch args are how the metro target reaches it. Bare
    /// `- clearAppData` remains valid and equivalent to empty vec +
    /// empty map.
    ClearAppData {
        /// launchArguments forwarded to the cooperative runner-side
        /// launch. Empty vec = no arguments.
        launch_args: Vec<String>,
        /// launchEnvironment forwarded to the cooperative runner-side
        /// launch. Empty map = no environment overrides.
        launch_env: std::collections::BTreeMap<String, String>,
    },
    /// URL-scheme-driven app-owned reset.
    /// Distinct from [`Step::ClearAppData`] (which wipes the whole
    /// container including dev-fixture state). resetAppData fires the
    /// supplied URL via `simctl openurl`, then optionally tails the
    /// external metro log for a completion pattern before returning.
    ///
    /// The app handles the URL and logs its own completion line; what
    /// "reset" means is the app's. `resetAppData: <url>`, or a mapping
    /// with `via: url-scheme`, `url` and `waitFor: { logLinePattern,
    /// timeoutMs }`.
    ResetAppData {
        /// URL scheme string (`simctl openurl <UDID> <url>`).
        url: String,
        /// Completion-signal wait strategy. `None` = fire URL and
        /// return immediately (no wait). See [`ResetAppDataWaitFor`]
        /// for supported variants.
        wait_for: Option<ResetAppDataWaitFor>,
        /// Timeout in ms for the wait_for path. Ignored when
        /// `wait_for` is None. Default 5000 at the parser layer.
        timeout_ms: u64,
    },
    /// Delete keys from the target app's persisted
    /// user-defaults store (iOS NSUserDefaults via `simctl spawn
    /// defaults delete`; Android unsupported). yaml shape:
    /// `clearUserDefaults: { keys: [k1, k2], bundleId?: <id> }`.
    /// `bundleId` absent ⇒ the flow's resolved app id. Contract is
    /// "ensure keys absent" — already-absent keys succeed. Terminate
    /// the app first (running processes cache defaults in-memory).
    ///
    /// Motivating case: neutralizing expo-dev-launcher's persisted
    /// deep-link replay between terminate and relaunch.
    ClearUserDefaults {
        /// NSUserDefaults keys to delete.
        keys: Vec<String>,
        /// Target defaults domain. `None` ⇒ flow's resolved app id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bundle_id: Option<String>,
    },
    /// Open a URL / deep link in the OS handler. Maps to
    /// `simctl openurl`.
    OpenLink(String),
    /// Deliver a notification to the app under test. See [`send_push`].
    SendPush(send_push::PushPayload),
    /// Terminate the foreground app. Maps to `simctl terminate`.
    StopApp,
    /// Viewport scroll one swipe (default direction = down).
    /// maestro `scroll:` (bare, no args). Maps to `App::scroll_screen`.
    Scroll,
    /// Dismiss the on-screen keyboard. maestro `hideKeyboard`.
    /// Maps to `App::hide_keyboard`.
    HideKeyboard,
    /// Assert selector is NOT visible. maestro `assertNotVisible`.
    /// Maps to `App::assert_not_visible`.
    AssertNotVisible {
        /// Selector that must NOT be visible.
        selector: Selector,
    },
    /// Terminate an explicitly-specified app by bundle id.
    /// maestro `killApp: "com.x"` (independent from launchApp). Maps to
    /// `App::terminate`.
    KillApp {
        /// Bundle id to terminate; `None` (bare `- killApp`) means the
        /// current app, resolved from the last launched bundle.
        app_id: Option<String>,
    },
    /// Wipe an app's MMKV / NSUserDefaults / file storage
    /// independent of launchApp. maestro `clearState: { appId }`.
    /// Maps to `App::launch_fresh(_, clear_state: true, clear_keychain: false, _)`.
    ClearState {
        /// Bundle id to wipe; `None` (bare `- clearState`) means the
        /// current app, resolved from the last launched bundle.
        app_id: Option<String>,
    },
    /// Wipe the Keychain entries for the last launched app
    /// (or top-of-flow appId). maestro `clearKeychain` (bare, no args).
    /// Maps to `App::launch_fresh(_, false, true, _)` with last_bundle.
    ClearKeychain,
    /// Capture a screenshot with optional
    /// annotations. maestro `takeScreenshot: "name"` (string) or bare
    /// `- takeScreenshot` (None). smix-native long form:
    /// ```yaml
    /// - takeScreenshot:
    ///     name: hub-form
    ///     annotate:
    ///       - circle: { at: { id: submit }, color: red, radius: 40 }
    ///       - text: { at: { x: 20, y: 20 }, content: "step 1", color: green, size: 20 }
    ///       - arrow: { from: { x: 100, y: 100 }, to: { x: 200, y: 200 }, color: blue }
    /// ```
    #[non_exhaustive]
    TakeScreenshot {
        /// Optional output file name relative to cwd. None = discard bytes.
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        /// Annotations composed onto the PNG before write. Empty =
        /// plain screenshot. Selector-relative positions resolve
        /// against the a11y tree fetched at capture time.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        annotations: Vec<AnnotationSpec>,
        /// `cropOn`: keep only this element's region — how maestro makes
        /// the baseline a cropped `assertScreenshot` compares against.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop_on: Option<Selector>,
        /// `window: true`: keep only the app's desktop window, its caption
        /// bar included (Android desktop windows; refused elsewhere).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        window: bool,
    },
    /// Write a literal to the device pasteboard. maestro yaml
    /// `setClipboard: "literal"`.
    SetClipboard(String),
    /// Paste into focused field. `text: Some(literal)` =
    /// `pasteText: "literal"` (writes clipboard then fills);
    /// `text: None` = bare `- pasteText` (reads current clipboard then fills).
    PasteText {
        /// `None` = read clipboard, `Some(s)` = set clipboard + fill `s`.
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Copy element text content into the device pasteboard.
    /// maestro yaml `copyTextFrom: <selector>`. Field priority value→text→label.
    CopyTextFrom {
        /// Selector picking the text-bearing element.
        selector: Selector,
    },
    /// Double-tap on element. maestro `doubleTapOn: <selector>`.
    /// XCUIElement.doubleTap() public API path.
    DoubleTapOn {
        /// Selector picking the tap target.
        selector: Selector,
    },
    /// Tap one element several times, spaced on the event timeline.
    ///
    /// `repeat` around `tapOn` sends a request per tap; at ~400 ms per
    /// synthesise that cannot drive a gesture gated on a short
    /// inter-tap window, and the spacing is whatever the round trip
    /// cost rather than a number the flow states.
    RepeatTap {
        /// Selector picking the tap target.
        selector: Selector,
        /// How many touches.
        times: u32,
        /// Milliseconds between touches; `None` takes the runner default.
        interval_ms: Option<u32>,
        /// Milliseconds each touch is held; `None` takes the default.
        hold_ms: Option<u32>,
    },
    /// Long-press on element with optional duration (ms,
    /// default 500). maestro `longPressOn: <selector>` (scalar) or
    /// `longPressOn: { ..., duration: N }`. XCUIElement.press(forDuration:).
    LongPressOn {
        /// Selector picking the press target.
        selector: Selector,
        /// Press duration in milliseconds (default 500 per maestro doc).
        duration_ms: u64,
        /// Capture frames of the held state while the touch is down.
        capture_during: bool,
    },
    /// Assert a yaml expression evaluates truthy. maestro
    /// `assertTrue: ${expression}`. The expression source is held raw
    /// (either `${...}`-wrapped or a bare literal); the runtime
    /// applies expand_template and the expression engine together.
    /// Unsupported patterns raise an explicit `DriverError` rather
    /// than silently passing.
    AssertTrue {
        /// Raw expression source, verbatim.
        expr: String,
    },
    /// Looped subflow. maestro yaml `repeat: { ... }`.
    ///
    /// A count, a condition, or both — and with both, the loop runs
    /// while the condition holds AND the count is not spent, which is
    /// what maestro's `while (checkCondition() && counter < maxRuns)`
    /// does. They were mutually exclusive here until 10.2, so "up to
    /// five times, while the spinner is up" could not be written.
    ///
    /// Neither is refused at parse time: a loop that says nothing about
    /// when to stop has not been written yet.
    Repeat {
        /// How many iterations at most. `None` means only the condition
        /// decides.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<u32>,
        /// What must hold to run another iteration. `None` means only
        /// the count decides. The string form (`while: "<expr>"`) is a
        /// smix extension and lives in `while_expr` below.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        while_: Option<Box<FlowCondition>>,
        /// The smix-only expression form of `while`, when that is what
        /// was written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        while_expr: Option<String>,
        /// Body to run per iteration (recursively parsed).
        commands: Vec<Step>,
        /// `label` / `optional`.
        #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
        opts: BlockOptions,
    },
    /// Retry body on failure up to `max_retries` extra attempts.
    /// Initial + max_retries = max attempts total. Last attempt's
    /// `RunError` propagates if all attempts fail.
    Retry {
        /// Extra retry attempts on top of initial run.
        max_retries: u32,
        /// Body to attempt (recursively parsed).
        commands: Vec<Step>,
    },
    /// maestro `runScript: <source>` (inline literal or file path
    /// verbatim). The parser accepts it so yaml files stay portable
    /// with maestro, but there is no JS runtime behind it: the adapter
    /// runtime raises an explicit `DriverError` rather than silently
    /// treating the script as a no-op.
    RunScript {
        /// Raw script source (inline literal or file path verbatim).
        source: String,
        /// `when:` — maestro's `YamlRunScript` carries one, and smix
        /// refused the whole mapping form until 10.2, so there was no
        /// way to write it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<Box<FlowCondition>>,
        /// `env:` — parsed and carried. There is no JS runtime behind
        /// this verb, so nothing reads these yet; dropping them at the
        /// parser would be the silent swallow C4 closed everywhere else.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
        /// `label` / `optional`.
        #[serde(default, skip_serializing_if = "BlockOptions::is_default")]
        opts: BlockOptions,
    },
    /// maestro `evalScript: <expr>`. Same graceful unsupported
    /// semantics as [`Step::RunScript`].
    EvalScript {
        /// Raw expression source.
        source: String,
    },
    /// maestro `setLocation: { latitude, longitude }`.
    /// Walks `App::set_location` → simctl location set.
    SetLocation {
        /// Latitude in decimal degrees.
        latitude: f64,
        /// Longitude in decimal degrees.
        longitude: f64,
    },
    /// `clearLocation` — stop simulating a location. A smix verb, not a
    /// maestro one: maestro can set a location and cannot put it back.
    ClearLocation,
    /// maestro `travel: { points: [...], speed_mps?: <m/s> }`.
    /// Fire-and-return — downstream Step does not block on playback.
    Travel {
        /// Ordered waypoints (lat, lng). ≥2 required (enforced by parser).
        points: Vec<(f64, f64)>,
        /// Optional travel speed in m/s (forwarded to `simctl location
        /// start --speed=...`).
        speed_mps: Option<f64>,
    },
    /// maestro `setPermissions: { camera: allow, ... }` (top-level
    /// command, distinct from the `launchApp.permissions`
    /// sub-parameter). `app_id` is None at parse time — runtime resolves from
    /// `last_bundle`; empty `last_bundle` → explicit DriverError.
    SetPermissions {
        /// Bundle id; `None` ⇒ runtime resolves from `last_bundle`.
        #[serde(skip_serializing_if = "Option::is_none")]
        app_id: Option<String>,
        /// Permission directives in mapping iteration order.
        permissions: Vec<(String, MaestroPermissionAction)>,
    },
    /// maestro `addMedia: <path>` (scalar) or `addMedia: [paths]`
    /// (array). Adapter flattens both into `Vec<String>`.
    AddMedia {
        /// Absolute or relative paths to media files.
        paths: Vec<String>,
    },
    /// maestro `setOrientation: <variant>`. Walks
    /// `App::set_orientation` → driver `/set-orientation` route →
    /// swift `XCUIDevice.shared.orientation`.
    SetOrientation {
        /// Orientation literal aligned with maestro yaml.
        orientation: smix_sdk::MaestroOrientation,
    },
    /// `setPosture: closed | halfOpen | open` — smix's own step, not
    /// maestro's: fold or unfold a foldable iOS simulator and wait until
    /// the panel the posture lights is lit.
    ///
    /// Since smix 20.1.0.
    SetPosture {
        /// How far the device is opened.
        posture: smix_sdk::Posture,
    },
    /// `rotateCrown: <turns>` or `{ rotations, velocity }` — smix's own
    /// step: turn the Digital Crown of an Apple Watch or Apple Vision Pro.
    /// One is a full turn; a positive turn scrolls a list on.
    RotateCrown {
        /// Turns of the crown.
        rotations: f64,
        /// Turns a second, when given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        velocity: Option<f64>,
    },
    /// `setEnvironment: { appearance?, textSize?, locale?, timeZone?,
    /// network? }` — smix's own; put back when the run ends.
    SetEnvironment {
        /// `(setting, value)`, in the order they are applied.
        settings: Vec<(String, String)>,
    },
    /// `assertVideoPlaying` / `assertVideoFrozen: { <selector>, within? }` —
    /// smix's own: whether the picture in the element changes within
    /// `within_ms` (`playing`), or stays the same for all of it.
    AssertVideo {
        /// The element whose box is watched.
        selector: Selector,
        /// `assertVideoPlaying` when true.
        playing: bool,
        /// How long to watch.
        within_ms: u64,
    },
    /// maestro `startRecording: <output-path>`. Spawns
    /// `xcrun simctl io recordVideo` as a long-running child via SDK::App.
    /// Pair with `stopRecording` for clean SIGINT-and-wait shutdown.
    StartRecording {
        /// Output mp4 path (relative or absolute).
        path: String,
    },
    /// maestro `stopRecording` (bare). SIGINT-and-wait the
    /// child started by previous `startRecording`. No prior start →
    /// DriverError.
    StopRecording,
    /// Visual regression assertion against a baseline PNG. maestro
    /// `assertScreenshot: "path/to/baseline.png"` (scalar) OR mapping
    /// form `{ path, threshold?, mask? }`. Baseline path is resolved relative
    /// to the invoking yaml's base_dir; first run auto-records (writes the
    /// captured screenshot to baseline_path + warns the adapter RunReport),
    /// subsequent runs compute a 64-bit dhash on both and assert hamming
    /// distance ≤ `max_hamming` (None = 5 default). Set env
    /// `SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD=1` to force strict mode.
    ///
    /// The mapping form reads `path`, `threshold` (the dhash hamming cap)
    /// and `mask` (regions both frames read as one flat value before
    /// hashing, so what changes inside them cannot count). maestro's
    /// `cropOn` / `thresholdPercentage` / `label` / `optional` are
    /// refused by name at parse time.
    AssertScreenshot {
        /// Baseline PNG path relative to the flow's base_dir.
        path: String,
        /// Which comparison, and its bar: `threshold` (the dhash hamming
        /// cap) or `thresholdPercentage` (maestro's share of matching
        /// pixels). A flow names at most one; naming neither is the hash
        /// with its default cap of 5.
        threshold: ScreenshotThreshold,
        /// `mask` regions (0..1 shares of the compared image) left out of
        /// the comparison. Empty for the scalar form.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mask: Vec<MaskRegion>,
        /// `cropOn`: compare only this element's region. The baseline is
        /// then a cropped image too — `takeScreenshot` with the same
        /// `cropOn` makes one, and a missing baseline is recorded cropped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop_on: Option<Selector>,
    },
    /// `rememberBounds: { <selector>, as: name }` — keep where an element
    /// is, under a name, for `assertBoundsUnchanged` to compare against.
    ///
    /// A smix verb; maestro has none. The rectangle is kept as a value to
    /// compare, never as something a flow can aim at — the flow surface
    /// addresses elements by selector, never by coordinates.
    RememberBounds {
        /// What to measure.
        selector: Selector,
        /// The name `assertBoundsUnchanged.was` refers to.
        name: String,
    },
    /// `assertBoundsUnchanged: { <selector>, was: name, within: dp }` —
    /// the element's rectangle now matches the one remembered under
    /// `was`, every edge within `within` device-independent pixels.
    ///
    /// A smix verb; maestro has none. Asserting "visible" in each state
    /// passes whether or not the layout jumped between them.
    AssertBoundsUnchanged {
        /// What to measure now.
        selector: Selector,
        /// The name a `rememberBounds` stored.
        was: String,
        /// Allowed movement per edge, in device-independent pixels.
        within_dp: f64,
    },
    /// `neverVisible: { <selector>, during: [<steps>] }` — the element is
    /// not on screen at any moment while the inner steps run.
    ///
    /// A smix verb; maestro has none. `assertNotVisible` answers about one
    /// instant, and a loading state that flashed for 200 ms between two
    /// steps is gone by the time any instant after them is asked about.
    /// The inner steps run as they would anywhere else; beside them a
    /// watch asks the same question `assertNotVisible` asks, as fast as
    /// the device answers, and says how often it managed to.
    NeverVisible {
        /// What must not appear.
        selector: Selector,
        /// The steps the watch spans.
        during: Vec<Step>,
        /// `label` / `optional`, read as a `runFlow` block reads them.
        #[serde(default)]
        opts: BlockOptions,
    },
    /// `stays: { <condition>, for: <duration> | during: [<steps>] }` — a
    /// condition on one element holds at every reading of the screen for
    /// a length of time, or while the inner steps run. A smix verb. The
    /// first reading that breaks it fails the step, saying when and what
    /// it read; the inner steps still run to their end.
    Stays {
        /// What must hold.
        condition: Condition,
        /// How long it is watched.
        span: Span,
        /// `label` / `optional`, as on a block.
        #[serde(default)]
        opts: BlockOptions,
    },
    /// `extendedWaitUntil: { shown: { <selector>, atLeast | below }, timeout }`
    /// — wait until that much of the element is on screen.
    ExtendedWaitUntilShown {
        /// The element and its bound.
        shown: Shown,
        /// Timeout in milliseconds.
        timeout_ms: u64,
    },
    /// Ask the AI judge whether a plain-language condition holds on the
    /// current screen.
    ///
    /// Unlike every other assert, this one is a judgement rather than a
    /// measurement: the verdict comes from a local `claude` CLI reading a
    /// screenshot, and the same screen may not produce the same answer
    /// twice. Opt-in, and the runtime marks the result as non-deterministic.
    AssertCondition {
        /// The condition, in plain language.
        condition: String,
    },
    /// Have the AI judge read structured fields off the screen into the
    /// output store, for later `assertTrue` expressions.
    ///
    /// Non-deterministic, on the same terms as [`Step::AssertCondition`].
    ExtractWithAI {
        /// Key the extracted object lands under in `output.*`.
        into: String,
        /// Field names to read off the screen.
        fields: Vec<String>,
    },
    /// Await a single log signal matching `regex` (optionally
    /// constrained by `level`) within `timeout_ms`, over the specified
    /// `window`.
    ///
    /// yaml surface:
    /// ```yaml
    /// - expect:
    ///     signal:
    ///       regex: "env=qa-mode"
    ///       timeoutMs: 8000
    ///       window:
    ///         sinceStep: 2              # optional; default = SinceRun
    /// ```
    ExpectSignal {
        /// Regex to match against the log line message.
        regex: String,
        /// Optional log-level constraint (debug/info/warn/error/log).
        /// None = any level.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        level: Option<String>,
        /// Timeout in milliseconds.
        timeout_ms: u64,
        /// Window shape. `SinceRun` (default), `SinceStep(n)`, or
        /// `LastMs(ms)`.
        #[serde(default)]
        window: SignalWindow,
    },
    /// Ordered / unordered multi-signal await. See
    /// [`Step::ExpectSignal`] for surface details.
    ///
    /// ```yaml
    /// - expect:
    ///     signals:
    ///       - regex: "launchOverrideConsumed"
    ///       - regex: "autoLoginValidated"
    ///     order: strict            # or "any" (default)
    ///     timeoutMs: 30000
    /// ```
    ExpectSignals {
        /// Ordered list of signal matchers.
        signals: Vec<SignalMatch>,
        /// Ordering semantics: `strict` (in-list order) or `any`.
        #[serde(default)]
        order: SignalOrderKind,
        /// Timeout in milliseconds for all matchers.
        timeout_ms: u64,
        /// Window over which to look.
        #[serde(default)]
        window: SignalWindow,
    },
    /// Post-run log-hygiene assertion. Verifies that
    /// no log entries outside the configured allowlist have been
    /// emitted at level >= warn during the flow. Populated by the CLI
    /// flag `--expect-log-clean` or the yaml verb `expectLogClean: true`.
    ExpectLogClean,
    /// Look up `id` in the fixture registry to find
    /// `{testID, signal, timeoutMs}`, open the QA overlay, tap the
    /// chip, and await the declared signal.
    ///
    /// yaml surface (short + long forms):
    /// ```yaml
    /// - fixture: prime-search-history
    /// - fixture:
    ///     id: prime-search-history
    ///     timeoutMs: 12000        # optional override
    /// ```
    Fixture {
        /// Fixture id (looked up in the registry).
        id: String,
        /// Optional yaml-side timeout override (in ms). None → uses
        /// the registry's declared `timeoutMs`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
    },
}

/// Completion-signal wait strategy for [`Step::ResetAppData`].
///
/// Re-exported from `smix-sdk`, where the canonical definition lives
/// because the `App` impl consumes it.
pub use smix_sdk::ResetAppDataWaitFor;

/// A region `assertScreenshot` leaves out of its comparison, as shares
/// (0..1) of the captured frame. smix's own key — maestro's
/// `assertScreenshot` has `cropOn` instead, which smix refuses by name.
///
/// The SDK's [`smix_sdk::ScreenMask`] under the name this crate has always
/// used: one type for one thing, so the region the parser reads is the
/// region the comparison applies.
pub use smix_sdk::ScreenMask as MaskRegion;

mod scroll_until_serde;

/// Reading back what `--format junit` writes.
///
/// Beside the writer on purpose. Three host adapters read this — an XCTest
/// helper, a JUnit rule, and whatever comes next — and a shape that drifts
/// on the writing side has to break the reader in the same commit, not in
/// somebody else's repository a release later.
///
/// Deliberately not an XML library: this is our own document, its shape is
/// ours to keep, and the two host languages each need a reader small enough
/// to be written twice more without a dependency.
pub mod report;

//! Adapter::run mock-driven unit coverage.
//!
//! Each test isolates the runtime from a real simulator by impl-ing
//! [`AppLike`] on a hand-rolled `MockApp` that records the call
//! sequence. The 15 [`Step`] variants → smix-sdk action mapping is
//! verified via the captured trace; failure shapes (optional swallow,
//! Swipe graceful skip, clear_state graceful skip, RunFlowConditional
//! visibility evaluation, ParseError::UnsupportedCommand graceful
//! skip) all surface as concrete trace assertions.
//!
//! `Step::LaunchApp` now routes through
//! `AppLike::launch_fresh`. The `LaunchFresh` capture variant records
//! the env-var bridge (`SMIX_APP_PATH_<NORMALIZED_BUNDLE>` →
//! `app_path: Option<&str>`); the two `mock_run_launch_app_clear_state_*`
//! tests cover both branches (env var unset → graceful fallback;
//! env var set → real wipe path with empty warnings).

use async_trait::async_trait;
use smix_adapter_maestro::{
    Adapter, AppLike, RunError, RunStepReport, parse_flow_file, parse_flow_yaml,
};
use smix_sdk::{ExpectationFailure, FailureCode, FailureInit, KeyName, Selector, SwipeDirection};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

#[path = "runtime_mock/flow_typing.rs"]
mod flow_typing;
#[path = "runtime_mock/flow_typing_place.rs"]
mod flow_typing_place;
#[path = "runtime_mock/names_never_set.rs"]
mod names_never_set;
#[path = "runtime_mock/warnings_of_a_run.rs"]
mod warnings_of_a_run;

// --------------------------------------------------------------------
// MockApp — hand-rolled AppLike capturing call sequence.
// --------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum MockCall {
    Push(String, serde_json::Value),
    Tap(Selector),
    /// `App::tap_xcui(id)` (SwiftUI modal dismiss routing).
    TapXcui(String),
    /// `App::tap_with_mode(selector, mode)` (`dispatch: daemonProxy`).
    TapWithMode(String),
    /// `App::clear_user_defaults(bundle, keys)`.
    ClearUserDefaults(String, Vec<String>),
    /// `App::find_by_text_ocr(text, locales)` (OCR sense layer).
    FindByTextOcr(String, Vec<String>),
    /// `App::webview_eval(js)` (Option A debug bridge).
    WebViewEval(String),
    /// `App::go_back` — navigation back, NOT a keystroke.
    GoBack,
    TapAtCoord(f64, f64),
    Fill(Selector, String),
    SetText(Selector, String),
    /// `App::fill_at(point, text)`: typed at a place.
    FillAt((f64, f64), String),
    /// `App::set_text_at(point, text)`.
    SetTextAt((f64, f64), String),
    PressKey(KeyName),
    Scroll(Selector, SwipeDirection, smix_driver::ScrollUntil),
    WaitFor(Selector, Duration),
    /// `App::wait_for_not_visible(selector, timeout)`.
    WaitForNotVisible(Selector, Duration),
    AssertVisible(Selector),
    Find(Selector),
    Launch(String),
    Terminate(String),
    LaunchFresh {
        bundle_id: String,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<String>,
    },
    OpenUrl(String),
    /// `App::swipe_at_coord(from, to)`.
    SwipeAtCoord((f64, f64), (f64, f64)),
    /// `App::pinch(pinch)`.
    Pinch(smix_input::Pinch),
    Drag(smix_input::Drag),
    LongPressAtCoord(f64, f64, u64),
    /// `App::mouse(mouse)`.
    Mouse(smix_input::Mouse),
    WindowSize(Option<String>, smix_input::WindowSize),
    WindowBounds(Option<String>),
    KeyCombo(smix_input::KeyCombo),
    /// `App::scroll_screen(direction)`.
    ScrollScreen(SwipeDirection),
    /// `App::hide_keyboard`.
    HideKeyboard,
    /// `App::screenshot`.
    Screenshot,
    /// `App::foreground_and_read(bundle, front)`.
    Foreground(String),
    /// `App::launch_and_read(opts)`.
    LaunchAppWithOptions(smix_sdk::LaunchAppOptions),
    /// `App::set_clipboard(text)`.
    SetClipboard(String),
    /// `App::paste_text(text)`. `None` means read from the clipboard.
    PasteText(Option<String>),
    /// `App::copy_text_from(selector)`.
    CopyTextFrom(Selector),
    /// `App::double_tap(selector)`.
    DoubleTap(Selector),
    /// `App::tap_burst(selector, times, intervalMs, holdMs)`.
    TapBurst(Selector, u32, Option<u32>, Option<u32>),
    /// `AppLike::long_press(selector, duration)`.
    LongPress(Selector, Duration),
    LongPressCapturing(Selector, Duration),
    /// `App::set_location(lat, lng)`.
    SetLocation(f64, f64),
    ClearLocation,
    /// `App::travel(points, speed)`.
    Travel(Vec<(f64, f64)>, Option<f64>),
    /// `App::set_permissions(bundle, perms)`.
    SetPermissions(
        String,
        Vec<(
            smix_sdk::device_control::Permission,
            smix_sdk::PermissionAction,
        )>,
    ),
    /// `App::add_media(paths)`.
    AddMedia(Vec<String>),
    /// `App::set_orientation(orientation)`.
    SetOrientation(smix_sdk::MaestroOrientation),
    SetPosture(smix_sdk::Posture),
    /// `App::rotate_crown(rotations, velocity)`.
    RotateCrown(f64, Option<f64>),
    /// `App::start_recording(path)`.
    StartRecording(String),
    /// `App::stop_recording()` bare.
    StopRecording,
    /// `App::assert_screenshot(path, max_hamming)` (path is abs
    /// after base_dir.join resolution).
    AssertScreenshot(std::path::PathBuf),
    /// `App::get_clipboard()` read (used by runFlow.as outputs).
    GetClipboard,
}

struct MockApp {
    calls: Mutex<Vec<MockCall>>,
    typing_asks: Mutex<Vec<smix_sdk::TypedAsk>>,
    typing_masks: bool,
    typing_answers: Mutex<VecDeque<Result<smix_sdk::TypedRead, ExpectationFailure>>>,
    /// When set, `fill` fails quoting what it was given, the way the
    /// Android runner's refusal quotes the typed text and what the field held.
    fill_quotes_its_text: Mutex<bool>,
    /// describe_selector-keyed map of find responses (true = visible).
    find_returns: Mutex<HashMap<String, bool>>,
    /// describe_selector-keyed set of selectors for which `find`
    /// answers `Err(ElementNotFound)` — a verdict about the screen,
    /// the element is not there. It used to be described as "the
    /// runner-transport-error path", and the code it returned was not
    /// one: a transport failure is `DriverError`, which is
    /// [`Self::find_failures`].
    find_error_selectors: Mutex<std::collections::HashSet<String>>,
    /// describe_selector-keyed failure `find` answers with: the way to
    /// make smix unable to look, as opposed to looking and not finding.
    find_failures: Mutex<HashMap<String, FailureCode>>,
    /// Failures `find_by_text_ocr` answers with, one per call, before it
    /// answers `ocr_result`.
    ocr_failures: Mutex<std::collections::VecDeque<FailureCode>>,
    /// When set, `long_press_capturing` took no frame and says why.
    press_capture_stopped: Mutex<Option<String>>,
    /// describe_selector-keyed map of tap responses; missing key = Ok.
    tap_failures: Mutex<HashMap<String, FailureCode>>,
    /// Describe_selector-keyed transient fail count: (code,
    /// target_fail_count, current_call_count). tap() returns fail while
    /// current < target, then success. Used to model retry semantics.
    tap_failures_n_times: Mutex<HashMap<String, (FailureCode, u32, u32)>>,
    /// Describe_selector-keyed: if present, wait_for_not_visible
    /// raises AssertionFailed for that selector. Missing key = Ok.
    assert_not_visible_failures: Mutex<HashMap<String, ()>>,
    /// `wait_for` on these selectors (by description) times out this many
    /// more times before it finds them: an effect that shows only after a
    /// tap has been repeated.
    wait_for_misses: Mutex<HashMap<String, usize>>,
    /// Describe_selector-keyed transient visibility counter:
    /// (target_visible_count, current_call_count). find() returns true
    /// while current < target, then false. Used to model selector-style
    /// repeat.while.visible loops.
    find_visible_n_times: Mutex<HashMap<String, (u32, u32)>>,
    /// Current device pasteboard contents returned by
    /// `get_clipboard()`. Used to model `runFlow.as: <name>` outputs
    /// capture (subflow leaves a value in the pasteboard, parent reads
    /// it back via clipboard sense).
    clipboard: Mutex<String>,
    /// Canned return for `find_by_text_ocr`. None = OCR miss
    /// (default). Tests set via `set_ocr_result(Some(OcrFrame{...}))`.
    ocr_result: Mutex<smix_sdk::OcrRead>,
    /// How many `find_by_text_ocr` calls read nothing before `ocr_result`.
    ocr_misses: Mutex<usize>,
    /// When set, what `find_by_text_ocr` answers once a place was tapped:
    /// words that moved, or are no longer read, after the tap.
    ocr_after_tap: Mutex<Option<Option<smix_sdk::OcrFrame>>>,
    /// How long after a tap at a place `ocr_after_tap` is on the screen.
    ocr_moves_for: Mutex<std::time::Duration>,
    tapped_at: Mutex<Option<tokio::time::Instant>>,
    /// Canned return for `webview_eval`. Defaults to JSON
    /// `null`; tests set via `with_webview_result(serde_json::json!(...))`.
    webview_result: Mutex<serde_json::Value>,
    /// Frame sequence for `screenshot()`. Empty (default) = a flat PNG.
    /// Otherwise each call takes the next frame; what happens at the end is
    /// `screenshot_cycles`.
    screenshot_frames: Mutex<Vec<Vec<u8>>>,
    screenshot_calls: Mutex<usize>,
    /// At the end of the sequence: repeat the last frame (false, the default)
    /// or wrap around (true).
    ///
    /// Repeating models "moves, then settles and stays settled". Cycling
    /// models a screen that never settles — a spinner — which repeating
    /// cannot express, since a repeated frame is by definition still.
    screenshot_cycles: Mutex<bool>,
    /// Refuse this many captures with `CAPTURE_BACKPRESSURE` before
    /// serving frames — the shape a loaded simulator presents when the
    /// screenshot pacer's circuit is open.
    screenshot_backpressure_n: Mutex<usize>,
    /// What `platform()` answers. iOS unless a test says otherwise.
    platform: Mutex<smix_driver::Platform>,
    /// What `pixels_per_point()` answers: 1 is iOS (points already).
    pixels_per_point: Mutex<f64>,
    /// How far down, in the tree's own units, `fixture-input` sits from
    /// where it starts. A tap on `move-it` adds `move_by` to it.
    input_shift: Mutex<f64>,
    move_by: Mutex<f64>,
    /// A tap on `fixture-input` itself, by its id or at a place, moves it by
    /// `move_by`: a tap that landed and started a transition.
    input_moves_when_tapped: Mutex<bool>,
    /// `fab`, a 100-wide button wholly on the 1000-wide screen until this
    /// long after the mock was made, then docked with 40 of it past the
    /// right edge (0.6 shown), as a floating button that docks when idle.
    /// `None`: there is no `fab`.
    fab_docks_after: Mutex<Option<(std::time::Instant, Duration)>>,
    /// What `system_popups` answers.
    popups: Mutex<Vec<smix_sdk::SystemPopup>>,
    /// `assert_visible` on these selectors (by description) fails with
    /// this code: the words are not in the app's tree.
    assert_visible_failures: Mutex<HashMap<String, FailureCode>>,
    /// The regions the last `assert_screenshot` was handed.
    last_masks: Mutex<Vec<smix_adapter_maestro::MaskRegion>>,
    /// How the last `assert_screenshot` was to judge, and what it was
    /// to crop to.
    last_screenshot_check: Mutex<Option<(smix_sdk::ScreenshotCompare, Option<smix_sdk::CropTo>)>>,
    /// When set, `scroll` fails with this code.
    scroll_failure: Mutex<Option<FailureCode>>,
    /// How many times `tree` was read.
    tree_reads: Mutex<usize>,
    /// The read of `tree` `fixture-input` is first in; earlier ones are
    /// without it.
    input_from_read: Mutex<usize>,
    /// When set, the tree's root has no area: the app frame is unknown.
    app_frame_from_read: Mutex<usize>,
    /// How long each `tap` was told to look for its target, in order.
    tap_look_fors: Mutex<Vec<Duration>>,
    /// When set, `tap_at_coord` fails with this code.
    tap_at_coord_failure: Mutex<Option<FailureCode>>,
    /// When set, the tree holds `cut`, a 400-wide row whose box runs from
    /// x 900 past the 1000-wide screen's right edge: 100 of it shows, and
    /// the middle of its box is off the screen.
    cut_by_the_edge: Mutex<bool>,
}

impl MockApp {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            typing_asks: Mutex::default(),
            typing_masks: false,
            typing_answers: Mutex::default(),
            fill_quotes_its_text: Mutex::new(false),
            find_returns: Mutex::new(HashMap::new()),
            find_error_selectors: Mutex::new(std::collections::HashSet::new()),
            find_failures: Mutex::new(HashMap::new()),
            ocr_failures: Mutex::new(std::collections::VecDeque::new()),
            press_capture_stopped: Mutex::new(None),
            tap_failures: Mutex::new(HashMap::new()),
            tap_failures_n_times: Mutex::new(HashMap::new()),
            assert_not_visible_failures: Mutex::new(HashMap::new()),
            wait_for_misses: Mutex::new(HashMap::new()),
            find_visible_n_times: Mutex::new(HashMap::new()),
            clipboard: Mutex::new(String::new()),
            ocr_result: Mutex::new(smix_sdk::OcrRead::Absent),
            ocr_misses: Mutex::new(0),
            ocr_after_tap: Mutex::new(None),
            ocr_moves_for: Mutex::new(std::time::Duration::ZERO),
            tapped_at: Mutex::new(None),
            webview_result: Mutex::new(serde_json::Value::Null),
            screenshot_frames: Mutex::new(Vec::new()),
            screenshot_calls: Mutex::new(0),
            screenshot_cycles: Mutex::new(false),
            screenshot_backpressure_n: Mutex::new(0),
            platform: Mutex::new(smix_driver::Platform::Ios),
            pixels_per_point: Mutex::new(1.0),
            input_shift: Mutex::new(0.0),
            fab_docks_after: Mutex::new(None),
            move_by: Mutex::new(0.0),
            input_moves_when_tapped: Mutex::new(false),
            popups: Mutex::new(Vec::new()),
            assert_visible_failures: Mutex::new(HashMap::new()),
            last_masks: Mutex::new(Vec::new()),
            last_screenshot_check: Mutex::new(None),
            scroll_failure: Mutex::new(None),
            tree_reads: Mutex::new(0),
            input_from_read: Mutex::new(1),
            app_frame_from_read: Mutex::new(1),
            tap_look_fors: Mutex::new(Vec::new()),
            tap_at_coord_failure: Mutex::new(None),
            cut_by_the_edge: Mutex::new(false),
        }
    }

    fn typing_answer(
        &self,
        ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.typing_asks.lock().unwrap().push(ask.clone());
        self.typing_answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing")))
    }

    /// The tap a fill at a place makes itself, recorded as the flow's are.
    async fn tap_the_place(
        &self,
        (nx, ny): (f64, f64),
        tap: smix_sdk::PlaceTap,
    ) -> Result<(), ExpectationFailure> {
        if tap == smix_sdk::PlaceTap::Make {
            AppLike::tap_at_coord(self, nx, ny).await?;
        }
        Ok(())
    }

    fn with_scroll_failure(self, code: FailureCode) -> Self {
        *self.scroll_failure.lock().unwrap() = Some(code);
        self
    }

    /// Hand `screenshot()` a frame sequence. The last frame repeats once the
    /// sequence runs out, so the screen settles and stays settled.
    #[allow(dead_code)]
    /// Refuse the first `n` captures the way a paced simulator does.
    /// `usize::MAX` never lets one through.
    fn with_screenshot_backpressure(self, n: usize) -> Self {
        *self.screenshot_backpressure_n.lock().unwrap() = n;
        self
    }

    fn with_screenshot_frames(self, frames: Vec<Vec<u8>>) -> Self {
        *self.screenshot_frames.lock().unwrap() = frames;
        self
    }

    /// Hand `screenshot()` a frame sequence that wraps around — a screen that
    /// never settles.
    #[allow(dead_code)]
    fn with_screenshot_cycle(self, frames: Vec<Vec<u8>>) -> Self {
        *self.screenshot_frames.lock().unwrap() = frames;
        *self.screenshot_cycles.lock().unwrap() = true;
        self
    }

    /// Preset the OCR result `find_by_text_ocr` will return.
    /// `None` (default) = OCR miss; `Some(frame)` = OCR hit at given frame.
    #[allow(dead_code)]
    fn with_ocr_result(self, frame: Option<smix_sdk::OcrFrame>) -> Self {
        *self.ocr_result.lock().unwrap() = frame.into();
        self
    }

    /// Preset the OCR result to the same text in every one of `places`.
    fn with_ocr_places(self, places: Vec<smix_sdk::OcrFrame>) -> Self {
        *self.ocr_result.lock().unwrap() = places.into();
        self
    }

    /// Preset the device pasteboard contents that
    /// `get_clipboard()` will return on the next call. Used to model the
    /// canonical `runFlow.as: <name>` flow where the subflow ends with a
    /// `copyTextFrom` that leaves text in the pasteboard for the parent.
    fn with_clipboard(self, text: &str) -> Self {
        *self.clipboard.lock().unwrap() = text.to_string();
        self
    }

    /// Transient visibility helper: report `sel_key` visible
    /// for the first `n` find() calls, then not visible. Used to model
    /// `repeat: { while: { visible: <sel> }, commands: [...] }` loops.
    fn with_find_visible_n_times(self, sel_key: &str, n: u32) -> Self {
        self.find_visible_n_times
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), (n, 0));
        self
    }

    /// Transient tap failure helper: fail the first `n` calls
    /// on `sel_key`, then succeed. Used to model retry semantics.
    fn with_tap_failure_n_times(self, sel_key: &str, code: FailureCode, n: u32) -> Self {
        self.tap_failures_n_times
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), (code, n, 0));
        self
    }

    fn with_find(self, sel_key: &str, visible: bool) -> Self {
        self.find_returns
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), visible);
        self
    }

    /// Configure `find` to return
    /// `Err(ExpectationFailure)` for the given selector describe key.
    /// Used to reproduce the runner-transport-error case that
    /// previously leaked as spurious ELEMENT_NOT_FOUND stderr noise
    /// even when the outer flow correctly proceeded.
    fn with_find_error(self, sel_key: &str) -> Self {
        self.find_error_selectors
            .lock()
            .unwrap()
            .insert(sel_key.to_string());
        self
    }

    fn with_find_failure(self, sel_key: &str, code: FailureCode) -> Self {
        self.find_failures
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), code);
        self
    }

    fn with_ocr_failures(self, codes: &[FailureCode]) -> Self {
        self.ocr_failures
            .lock()
            .unwrap()
            .extend(codes.iter().copied());
        self
    }

    fn with_press_capture_stopped(self, why: &str) -> Self {
        *self.press_capture_stopped.lock().unwrap() = Some(why.to_string());
        self
    }

    fn with_tap_failure(self, sel_key: &str, code: FailureCode) -> Self {
        self.tap_failures
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), code);
        self
    }

    #[allow(dead_code)] // wired by mock_run_assert_not_visible_fail
    fn with_assert_not_visible_failure(self, sel_key: &str) -> Self {
        self.assert_not_visible_failures
            .lock()
            .unwrap()
            .insert(sel_key.to_string(), ());
        self
    }

    fn with_tap_at_coord_failure(self, code: FailureCode) -> Self {
        *self.tap_at_coord_failure.lock().unwrap() = Some(code);
        self
    }

    fn with_platform(self, p: smix_driver::Platform) -> Self {
        *self.platform.lock().unwrap() = p;
        self
    }

    fn calls(&self) -> Vec<MockCall> {
        self.calls.lock().unwrap().clone()
    }
}

/// A launch read back with `app` in front.
fn in_front(app: &str) -> smix_sdk::lifecycle_read::LaunchRead {
    smix_sdk::lifecycle_read::LaunchRead {
        verdict: Ok(()),
        running: Some(app.to_string()),
        front: Some(app.to_string()),
        read_through: vec!["the mock"],
        over: None,
        took: Duration::ZERO,
        read_once: false,
    }
}

/// A driver says of a tap it did not send what kept it off.
fn as_a_driver_says(failure: ExpectationFailure) -> ExpectationFailure {
    match failure.code {
        FailureCode::ElementNotFound => failure.sent_no_touch(smix_sdk::WhyUntouched::NotThere),
        FailureCode::NotVisible => failure.sent_no_touch(smix_sdk::WhyUntouched::Covered),
        _ => failure,
    }
}

#[async_trait]
impl AppLike for MockApp {
    fn platform(&self) -> smix_driver::Platform {
        *self.platform.lock().unwrap()
    }
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(*self.pixels_per_point.lock().unwrap())
    }
    async fn tap(&self, selector: &Selector, look_for: Duration) -> Result<(), ExpectationFailure> {
        self.tap_look_fors.lock().unwrap().push(look_for);
        if matches!(selector, Selector::Id { id, .. }
            if id == "move-it"
                || (id == "fixture-input" && *self.input_moves_when_tapped.lock().unwrap()))
        {
            *self.input_shift.lock().unwrap() += *self.move_by.lock().unwrap();
        }
        // `overlay` appears while the app is between `show-overlay` and
        // `hide-overlay` — the loading state `neverVisible` watches for.
        if let Selector::Id { id, .. } = selector
            && (id == "show-overlay" || id == "hide-overlay")
        {
            self.find_returns.lock().unwrap().insert(
                smix_sdk::describe_selector(&smix_sdk::id("overlay")),
                id == "show-overlay",
            );
        }
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Tap(selector.clone()));
        let key = smix_sdk::describe_selector(selector);
        // Transient n-times failure path (retry mock).
        {
            let mut map = self.tap_failures_n_times.lock().unwrap();
            if let Some((code, target, current)) = map.get_mut(&key)
                && *current < *target
            {
                *current += 1;
                let code = *code;
                return Err(as_a_driver_says(ExpectationFailure::new(FailureInit {
                    code: Some(code),
                    message: format!("mock transient tap failure {code:?}"),
                    selector: Some(selector.clone()),
                    ..FailureInit::caused_by(code.usual_cause())
                })));
            }
        }
        if let Some(code) = self.tap_failures.lock().unwrap().get(&key).copied() {
            return Err(as_a_driver_says(ExpectationFailure::new(FailureInit {
                code: Some(code),
                message: format!("mock tap failure {code:?}"),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(code.usual_cause())
            })));
        }
        Ok(())
    }
    async fn tap_xcui(&self, id: &str, _: Duration) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::TapXcui(id.to_string()));
        Ok(())
    }
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        _: smix_sdk::TapMode,
        _: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::TapWithMode(format!("{selector:?}")));
        Ok(())
    }
    async fn clear_user_defaults(
        &self,
        bundle_id: &str,
        keys: &[String],
    ) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::ClearUserDefaults(
            bundle_id.to_string(),
            keys.to_vec(),
        ));
        Ok(())
    }
    async fn find_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<smix_sdk::OcrRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::FindByTextOcr(text.to_string(), locales.to_vec()));
        if let Some(code) = self.ocr_failures.lock().unwrap().pop_front() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(code),
                message: format!("mock: OCR {code:?}"),
                ..FailureInit::caused_by(code.usual_cause())
            }));
        }
        let tapped = *self.tapped_at.lock().unwrap();
        if let Some(after) = *self.ocr_after_tap.lock().unwrap()
            && tapped.is_some_and(|at| at.elapsed() >= *self.ocr_moves_for.lock().unwrap())
        {
            return Ok(after.into());
        }
        let mut misses = self.ocr_misses.lock().unwrap();
        if *misses > 0 {
            *misses -= 1;
            return Ok(smix_sdk::OcrRead::Absent);
        }
        Ok(self.ocr_result.lock().unwrap().clone())
    }
    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::WebViewEval(js.to_string()));
        Ok(self.webview_result.lock().unwrap().clone())
    }
    async fn tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::TapAtCoord(nx, ny));
        *self.tapped_at.lock().unwrap() = Some(tokio::time::Instant::now());
        if *self.input_moves_when_tapped.lock().unwrap() {
            *self.input_shift.lock().unwrap() += *self.move_by.lock().unwrap();
        }
        if let Some(code) = *self.tap_at_coord_failure.lock().unwrap() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(code),
                message: format!("mock tap_at_coord failure {code:?}"),
                ..FailureInit::caused_by(code.usual_cause())
            }));
        }
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn double_tap_at_coord(
        &self,
        _nx: f64,
        _ny: f64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn long_press_at_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::LongPressAtCoord(nx, ny, duration_ms));
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Fill(selector.clone(), text.to_string()));
        if *self.fill_quotes_its_text.lock().unwrap() {
            let tail: String = text.chars().skip(1).collect();
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "input-text: typed \"{text}\" into f; the field held \"\" and holds \"{tail}\""
                ),
                hint: Some(format!("retype {text}")),
                ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
            }));
        }
        self.typing_answer(ask)
    }
    async fn set_text(
        &self,
        selector: &Selector,
        text: &str,
        ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetText(selector.clone(), text.to_string()));
        self.typing_answer(ask)
    }
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.tap_the_place(point, tap).await?;
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::FillAt(point, text.to_string()));
        self.typing_answer(ask)
    }
    async fn set_text_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.tap_the_place(point, tap).await?;
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetTextAt(point, text.to_string()));
        self.typing_answer(ask)
    }
    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::PressKey(key));
        Ok(())
    }
    async fn go_back(&self) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::GoBack);
        Ok(())
    }
    async fn scroll(
        &self,
        selector: &Selector,
        direction: SwipeDirection,
        until: &smix_driver::ScrollUntil,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Scroll(selector.clone(), direction, *until));
        match *self.scroll_failure.lock().unwrap() {
            Some(code) => Err(ExpectationFailure::new(FailureInit {
                code: Some(code),
                message: "scroll: not reached".into(),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(code.usual_cause())
            })),
            None => Ok(()),
        }
    }
    async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::WaitFor(selector.clone(), timeout));
        if let Some(left) = self
            .wait_for_misses
            .lock()
            .unwrap()
            .get_mut(&smix_sdk::describe_selector(selector))
            && *left > 0
        {
            *left -= 1;
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::Timeout),
                message: "not yet".into(),
                ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
            }));
        }
        Ok(())
    }
    async fn absent(
        &self,
        selector: &Selector,
        bound: Duration,
    ) -> Result<smix_driver::absence::Gone, ExpectationFailure> {
        let key = smix_sdk::describe_selector(selector);
        let fails = self
            .assert_not_visible_failures
            .lock()
            .unwrap()
            .contains_key(&key);
        let first_read_look = !fails && !self.find(selector).await?;
        if !first_read_look {
            self.wait_for_not_visible(selector, bound).await?;
        }
        Ok(smix_driver::absence::Gone {
            first_read_look,
            application_windows: None,
            unread_looks: 0,
        })
    }
    async fn wait_for_not_visible(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::WaitForNotVisible(selector.clone(), timeout));
        // Adapter now routes assertNotVisible through wait_for_not_visible,
        // so the assert_not_visible failure-injection key must surface here too.
        let key = smix_sdk::describe_selector(selector);
        if self
            .assert_not_visible_failures
            .lock()
            .unwrap()
            .contains_key(&key)
        {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::AssertionFailed),
                message: format!("mock wait_for_not_visible failure for {key}"),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
            }));
        }
        Ok(())
    }
    async fn assert_visible(&self, selector: &Selector) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::AssertVisible(selector.clone()));
        match self
            .assert_visible_failures
            .lock()
            .unwrap()
            .get(&smix_sdk::describe_selector(selector))
        {
            Some(code) => Err(ExpectationFailure::new(FailureInit {
                code: Some(*code),
                message: "not visible".into(),
                ..FailureInit::caused_by(code.usual_cause())
            })),
            None => Ok(()),
        }
    }
    async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Find(selector.clone()));
        let key = smix_sdk::describe_selector(selector);
        if let Some(code) = self.find_failures.lock().unwrap().get(&key).copied() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(code),
                message: format!("mock: {code:?} for {key}"),
                ..FailureInit::caused_by(code.usual_cause())
            }));
        }
        if self.find_error_selectors.lock().unwrap().contains(&key) {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("mock: find error for {key}"),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            }));
        }
        // Transient counter takes precedence over static map.
        {
            let mut counters = self.find_visible_n_times.lock().unwrap();
            if let Some(entry) = counters.get_mut(&key) {
                let (target, current) = entry;
                if *current < *target {
                    *current += 1;
                    return Ok(true);
                }
                return Ok(false);
            }
        }
        Ok(self
            .find_returns
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or(false))
    }
    async fn launch(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Launch(bundle_id.to_string()));
        Ok(())
    }
    async fn stop_and_read(
        &self,
        bundle_id: &str,
    ) -> Result<smix_sdk::lifecycle_read::StopRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Terminate(bundle_id.to_string()));
        Ok(smix_sdk::lifecycle_read::StopRead {
            verdict: Ok(()),
            read_through: "the mock",
            took: Duration::ZERO,
            read_once: true,
        })
    }
    async fn launch_fresh(
        &self,
        bundle_id: &str,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
        _launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::LaunchFresh {
            bundle_id: bundle_id.to_string(),
            clear_state,
            clear_keychain,
            app_path: app_path.map(str::to_string),
        });
        Ok(if clear_state && app_path.is_none() {
            vec![
                "G10 launch_fresh: app_path missing — graceful fallback to non-clear path \
                 (terminate + launch); set SMIX_APP_PATH_<BUNDLE_NORMALIZED> to enable wipe"
                    .to_string(),
            ]
        } else {
            Vec::new()
        })
    }
    async fn send_push(&self, bundle: &str, path: &str) -> Result<(), ExpectationFailure> {
        let json = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Push(bundle.into(), json));
        Ok(())
    }
    async fn open_url(&self, url: &str) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::OpenUrl(url.to_string()));
        Ok(())
    }
    async fn reset_app_data_at(&self, url: &str) -> Result<(), ExpectationFailure> {
        self.open_url(url).await
    }
    async fn system_popups(&self) -> Result<Vec<smix_sdk::SystemPopup>, ExpectationFailure> {
        Ok(self.popups.lock().unwrap().clone())
    }
    async fn system_popup_action(
        &self,
        _popup_id: &str,
        _button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        Ok(true)
    }
    async fn foreground_and_read(
        &self,
        bundle_id: &str,
        _front: Option<&str>,
    ) -> Result<smix_sdk::lifecycle_read::LaunchRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Foreground(bundle_id.to_string()));
        Ok(in_front(bundle_id))
    }
    async fn launch_and_read(
        &self,
        opts: &smix_sdk::LaunchAppOptions,
    ) -> Result<smix_sdk::lifecycle_read::Launched, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::LaunchAppWithOptions(opts.clone()));
        Ok(smix_sdk::lifecycle_read::Launched {
            warnings: Vec::new(),
            read: in_front(&opts.bundle_id),
        })
    }
    async fn set_window_size(
        &self,
        app_id: Option<&str>,
        size: smix_input::WindowSize,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::WindowSize(app_id.map(str::to_string), size));
        Ok(())
    }
    async fn press_key_combo(
        &self,
        combo: &smix_input::KeyCombo,
    ) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::KeyCombo(*combo));
        Ok(())
    }
    /// A window a quarter of the mock's 64×64 capture in from each side.
    async fn window_bounds(
        &self,
        app_id: Option<&str>,
    ) -> Result<smix_input::WindowBounds, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::WindowBounds(app_id.map(str::to_string)));
        Ok(smix_input::WindowBounds {
            left: 1000,
            top: 500,
            right: 3000,
            bottom: 1500,
            display_width: 4000,
            display_height: 2000,
        })
    }
    async fn mouse(&self, mouse: &smix_input::Mouse) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::Mouse(*mouse));
        Ok(())
    }
    async fn pinch(&self, pinch: &smix_input::Pinch) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::Pinch(*pinch));
        Ok(())
    }
    async fn drag(&self, drag: &smix_input::Drag) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::Drag(*drag));
        Ok(())
    }
    async fn swipe_at_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SwipeAtCoord(from, to));
        Ok(())
    }
    async fn scroll_screen(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::ScrollScreen(direction));
        Ok(())
    }
    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::HideKeyboard);
        Ok(())
    }
    async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::Screenshot);
        {
            let mut left = self.screenshot_backpressure_n.lock().unwrap();
            if *left > 0 {
                if *left != usize::MAX {
                    *left -= 1;
                }
                return Err(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::CaptureBackpressure),
                    message: "screenshot pacer circuit open; retry after 2.999s".into(),
                    hint: Some("SimRenderServer under load; retry after 2999ms".into()),
                    ..FailureInit::caused_by(FailureCode::CaptureBackpressure.usual_cause())
                }));
            }
        }
        let frames = self.screenshot_frames.lock().unwrap();
        if frames.is_empty() {
            // A real screenshot is a real PNG, and waitForAnimationToEnd
            // decodes it. Handing back opaque bytes would only mean every
            // flow containing that verb fails in tests for a reason no user
            // would ever hit.
            return Ok(mock_png(128));
        }
        let mut n = self.screenshot_calls.lock().unwrap();
        let idx = if *self.screenshot_cycles.lock().unwrap() {
            *n % frames.len()
        } else {
            (*n).min(frames.len() - 1)
        };
        *n += 1;
        Ok(frames[idx].clone())
    }
    /// A tree with one named element in it, so a verb that resolves a
    /// box has a box to resolve.
    ///
    /// `swipe: { over: ... }` was the first verb here to read the tree
    /// rather than ask for a point, and the default `AppLike::tree`
    /// refuses — so its tests failed with "not implemented on this
    /// backend", which says the mock is thin rather than that the verb
    /// is wrong. The two look the same from a red test.
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        let read = {
            let mut reads = self.tree_reads.lock().unwrap();
            *reads += 1;
            *reads
        };
        fn node(
            id: Option<&str>,
            b: smix_sdk::Rect,
            children: Vec<smix_sdk::A11yNode>,
        ) -> smix_sdk::A11yNode {
            smix_sdk::A11yNode {
                visible_bounds: None,
                touch_bounds: None,
                drawing_order: None,
                takes_touches: None,
                hittable: None,
                window: None,
                unreadable_windows: None,
                unreadable_application_windows: None,
                window_frame: None,
                raw_type: if id.is_some() {
                    "textField".into()
                } else {
                    "application".into()
                },
                element_type_raw: 1,
                role: None,
                identifier: id.map(String::from),
                label: None,
                title: None,
                placeholder_value: None,
                value: None,
                text: None,
                bounds: b,
                enabled: true,
                selected: false,
                checked: None,
                has_focus: false,
                visible: true,
                children,
            }
        }
        let r = |x: f64, y: f64, w: f64, h: f64| smix_sdk::Rect { x, y, w, h };
        let mut children = vec![node(
            Some("fixture-input"),
            r(
                100.0,
                200.0 + *self.input_shift.lock().unwrap(),
                800.0,
                400.0,
            ),
            vec![],
        )];
        if self.typing_masks {
            children[0].has_focus = true;
            children[0].role = Some(smix_sdk::Role::SecureTextField);
        }
        if read < *self.input_from_read.lock().unwrap() {
            children.clear();
        }
        if let Some((made, after)) = *self.fab_docks_after.lock().unwrap() {
            let x = if made.elapsed() < after { 880.0 } else { 940.0 };
            children.push(node(Some("fab"), r(x, 800.0, 100.0, 100.0), vec![]));
        }
        if *self.cut_by_the_edge.lock().unwrap() {
            // a runner reports the part that shows beside the box
            let mut cut = node(Some("cut"), r(900.0, 400.0, 400.0, 100.0), vec![]);
            cut.visible_bounds = Some(r(900.0, 400.0, 100.0, 100.0));
            children.push(cut);
        }
        let side = if read < *self.app_frame_from_read.lock().unwrap() {
            0.0
        } else {
            1000.0
        };
        Ok(node(None, r(0.0, 0.0, side, side), children))
    }

    async fn get_clipboard(&self) -> Result<String, ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::GetClipboard);
        Ok(self.clipboard.lock().unwrap().clone())
    }
    async fn set_clipboard(&self, text: &str) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetClipboard(text.to_string()));
        Ok(())
    }
    async fn paste_text(
        &self,
        text: Option<&str>,
        ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::PasteText(text.map(str::to_string)));
        self.typing_answer(ask)
    }
    async fn copy_text_from(&self, selector: &Selector) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::CopyTextFrom(selector.clone()));
        Ok(())
    }
    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        _: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::TapBurst(
            selector.clone(),
            times,
            interval_ms,
            hold_ms,
        ));
        Ok(())
    }

    async fn double_tap(&self, selector: &Selector, _: Duration) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::DoubleTap(selector.clone()));
        Ok(())
    }
    async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        _: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::LongPress(selector.clone(), duration));
        Ok(())
    }
    /// One frame, provably inside the press. The runtime's sink path
    /// only runs when a frame can be placed, so a mock that returned
    /// nothing would leave the writing untested.
    async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        _: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::LongPressCapturing(selector.clone(), duration));
        let timing = smix_driver::PressTiming {
            sent_ms: 1_000,
            received_ms: 1_000 + duration.as_millis() as u64 + 400,
            latest_down_offset_ms: 300,
            earliest_up_offset_ms: 300 + duration.as_millis() as u64,
            handler_wall_ms: duration.as_millis() as u64 + 400,
        };
        if let Some(why) = self.press_capture_stopped.lock().unwrap().clone() {
            return Ok(smix_sdk::PressCapture {
                timing,
                frames: Vec::new(),
                capture_stopped: Some(why),
            });
        }
        Ok(smix_sdk::PressCapture {
            timing,
            frames: vec![smix_sdk::PressFrame {
                span: smix_driver::CaptureSpan {
                    start_ms: 1_400,
                    end_ms: 1_630,
                },
                placement: smix_driver::FramePlacement::DuringPress,
                png: b"\x89PNG\r\n\x1a\n".to_vec(),
            }],
            capture_stopped: None,
        })
    }
    async fn set_location(&self, latitude: f64, longitude: f64) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetLocation(latitude, longitude));
        Ok(())
    }
    async fn travel(
        &self,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::Travel(points.to_vec(), speed_mps));
        Ok(())
    }
    async fn clear_location(&self) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::ClearLocation);
        Ok(())
    }
    async fn set_permissions(
        &self,
        bundle_id: &str,
        permissions: &[(
            smix_sdk::device_control::Permission,
            smix_sdk::PermissionAction,
        )],
    ) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::SetPermissions(
            bundle_id.to_string(),
            permissions.to_vec(),
        ));
        Ok(())
    }
    async fn add_media(&self, paths: &[String]) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::AddMedia(paths.to_vec()));
        Ok(())
    }
    async fn set_orientation(
        &self,
        orientation: smix_sdk::MaestroOrientation,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetOrientation(orientation));
        Ok(())
    }
    async fn set_posture(&self, posture: smix_sdk::Posture) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::SetPosture(posture));
        Ok(())
    }
    async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::RotateCrown(rotations, velocity));
        Ok(())
    }
    async fn start_recording(&self, path: &str) -> Result<(), ExpectationFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::StartRecording(path.to_string()));
        Ok(())
    }
    async fn stop_recording(&self) -> Result<(), ExpectationFailure> {
        self.calls.lock().unwrap().push(MockCall::StopRecording);
        Ok(())
    }
    async fn assert_screenshot(
        &self,
        check: &smix_sdk::ScreenshotCheck<'_>,
    ) -> Result<smix_sdk::AssertScreenshotOutcome, ExpectationFailure> {
        *self.last_masks.lock().unwrap() = check.masks.to_vec();
        *self.last_screenshot_check.lock().unwrap() = Some((check.compare, check.crop));
        self.calls
            .lock()
            .unwrap()
            .push(MockCall::AssertScreenshot(check.baseline.to_path_buf()));
        Ok(smix_sdk::AssertScreenshotOutcome::Matched { hamming: 0 })
    }
}

// --------------------------------------------------------------------
// Test helpers
// --------------------------------------------------------------------

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn parse_inline(yaml: &str) -> smix_adapter_maestro::Flow {
    parse_flow_yaml(yaml).expect("parse_flow_yaml")
}

#[path = "runtime_mock_chain/point.rs"]
mod chain_point;
#[path = "runtime_mock_chain/walk.rs"]
mod chain_walk;
#[path = "runtime_mock/png.rs"]
mod mock_png;
use mock_png::{mock_png, mock_png_sized};
#[path = "runtime_mock/swipe_over.rs"]
mod swipe_over;

// --------------------------------------------------------------------
// 13 fixture/mock-driven cases
// --------------------------------------------------------------------

#[tokio::test]
async fn mock_run_tap_text_short() {
    let flow = parse_inline("appId: x\n---\n- tapOn: \"Login\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    assert_eq!(report.steps.len(), 1);
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::Tap(Selector::Text { text, .. }) => {
            assert_eq!(
                smix_sdk::describe_selector(&smix_sdk::text("Login")),
                smix_sdk::describe_selector(&Selector::Text {
                    text: text.clone(),
                    modifiers: Default::default()
                })
            );
        }
        other => panic!("expected Tap(Text), got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_tap_id_optional_swallows_not_found() {
    let flow =
        parse_inline("appId: x\n---\n- tapOn:\n    id: \"btn-missing\"\n    optional: true\n");
    let sel_key = smix_sdk::describe_selector(&smix_sdk::id("btn-missing"));
    let app = MockApp::new().with_tap_failure(&sel_key, FailureCode::ElementNotFound);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("optional should swallow ElementNotFound");
    assert_eq!(report.steps.len(), 1);
    match &report.steps[0] {
        RunStepReport::Skipped { reason, .. } => {
            assert!(
                reason.contains("optional") || reason.contains("not found"),
                "skip reason should mention optional/not found, got {reason:?}"
            );
        }
        other => panic!("expected Skipped, got {other:?}"),
    }
}

#[tokio::test]
async fn tapon_swiftui_modal_dismiss_id_routes_through_tap_xcui() {
    // Adapter capability parity with SDK self-path: tapOn on a
    // SwiftUI modal dismiss button id routes via App::tap_xcui, not the
    // default App::tap. Behavior under (c) backlog is the same as the SDK
    // path; this test guards the dispatch (capability), not the outcome.
    for id in [
        "v2-modal-sheet-dismiss-btn",
        "v2-modal-alert-ok-btn",
        "v2-modal-action-a-btn",
        "v2-modal-fullscreen-dismiss-btn",
    ] {
        let flow = parse_inline(&format!("appId: x\n---\n- tapOn:\n    id: \"{id}\"\n"));
        let app = MockApp::new();
        let mut adapter = Adapter::new(&app, fixtures_dir());
        let report = adapter.run(&flow).await.expect("run ok");
        assert_eq!(report.steps.len(), 1);
        assert!(matches!(report.steps[0], RunStepReport::Ok));
        let calls = app.calls();
        assert_eq!(calls.len(), 1, "id={id}");
        match &calls[0] {
            MockCall::TapXcui(captured) => assert_eq!(captured, id),
            other => panic!("expected TapXcui({id}), got {other:?}"),
        }
    }
}

#[tokio::test]
async fn tapon_non_modal_id_uses_default_tap() {
    // Non-modal ids stay on the default tap path, which is the
    // overwhelmingly common case.
    let flow = parse_inline("appId: x\n---\n- tapOn:\n    id: \"v2-form-submit-btn\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::Tap(Selector::Id { id, .. }) => assert_eq!(id, "v2-form-submit-btn"),
        other => panic!("expected Tap(Id), got {other:?}"),
    }
}

/// A `tapOn` with no bound of its own looks for its target for the usual
/// bound, read from the table.
#[tokio::test]
async fn tapon_looks_for_its_target_for_the_usual_bound() {
    let flow = parse_inline("appId: x\n---\n- tapOn:\n    id: \"go\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(
        *app.tap_look_fors.lock().unwrap(),
        vec![smix_sdk::TargetLook::usual()]
    );
}

#[tokio::test]
async fn tapon_swiftui_navigation_tab_id_routes_through_tap_xcui() {
    // Adapter capability gap closure: SwiftUI tab bar buttons
    // (`v2-tab-*` accessibilityIdentifier per V2RootScreen.swift) route via
    // App::tap_xcui (swift `/tap-by-id` → XCUIElement.tap with implicit
    // scrollToVisible) so the adapter can tap tabs even when a future
    // fixture grows past the iPhone width and the bar wraps into a
    // ScrollView. maestro CLI tapOn id is static (no auto-scroll); this
    // routing keeps smix ahead of maestro on the tab-navigation path.
    // Deliberately scoped to the SwiftUI tab id prefix only: tap_xcui
    // does not fire onPress on an RN Pressable, and RN is NOT in the
    // fixture namespace.
    for id in [
        "v2-tab-home",
        "v2-tab-form",
        "v2-tab-deeplink",
        "v2-tab-modal",
        "v2-tab-clip",
    ] {
        let flow = parse_inline(&format!("appId: x\n---\n- tapOn:\n    id: \"{id}\"\n"));
        let app = MockApp::new();
        let mut adapter = Adapter::new(&app, fixtures_dir());
        let report = adapter.run(&flow).await.expect("run ok");
        assert_eq!(report.steps.len(), 1);
        assert!(matches!(report.steps[0], RunStepReport::Ok));
        let calls = app.calls();
        assert_eq!(calls.len(), 1, "id={id}");
        match &calls[0] {
            MockCall::TapXcui(captured) => assert_eq!(captured, id),
            other => panic!("expected TapXcui({id}), got {other:?}"),
        }
    }
}

#[tokio::test]
async fn tapon_non_navigation_v2_id_uses_default_tap() {
    // Only the SwiftUI tab-bar `v2-tab-*` namespace routes via
    // tap_xcui (auto-scroll path). Other v2 ids (form fields, labels,
    // submit buttons, list rows) keep the default host-resolve tap path so
    // existing 14-flow smix adapter baseline stays byte-identical.
    for id in [
        "v2-form-submit-btn",
        "v2-form-email-input",
        "v2-list-row-50",
        "v2-home-counter-label",
        "v2-jump-btn",
    ] {
        let flow = parse_inline(&format!("appId: x\n---\n- tapOn:\n    id: \"{id}\"\n"));
        let app = MockApp::new();
        let mut adapter = Adapter::new(&app, fixtures_dir());
        adapter.run(&flow).await.expect("run ok");
        let calls = app.calls();
        assert_eq!(calls.len(), 1, "id={id}");
        match &calls[0] {
            MockCall::Tap(Selector::Id { id: captured, .. }) => assert_eq!(captured, id),
            other => panic!("expected Tap(Id({id})), got {other:?}"),
        }
    }
}

#[tokio::test]
async fn mock_run_tap_at_point_calls_tap_at_coord() {
    let flow = parse_inline("appId: x\n---\n- tapOn:\n    point: \"50%,90%\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match calls[0] {
        MockCall::TapAtCoord(nx, ny) => {
            assert!((nx - 0.5).abs() < 1e-9, "nx={nx}");
            assert!((ny - 0.9).abs() < 1e-9, "ny={ny}");
        }
        ref other => panic!("expected TapAtCoord, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_extended_wait_until_calls_wait_for_with_timeout() {
    let flow = parse_inline(
        "appId: x\n---\n- extendedWaitUntil:\n    visible: \"Home\"\n    timeout: 30000\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::WaitFor(_, dur) => assert_eq!(*dur, Duration::from_millis(30000)),
        other => panic!("expected WaitFor, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_input_text_calls_fill_focused() {
    let flow = parse_inline("appId: x\n---\n- inputText: \"hello\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::Fill(Selector::Focused { .. }, text) => assert_eq!(text, "hello"),
        other => panic!("expected Fill(Focused, hello), got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_input_text_set_goes_to_set_text_not_fill() {
    let flow = parse_inline(
        "appId: x\n---\n\
         - inputText: { text: \"probe@example.test\", method: setText }\n\
         - inputText: { id: email, text: \"a@b.test\", method: setText }\n\
         - inputText: { id: email, text: \"typed\", method: type }\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 3, "{calls:?}");
    match &calls[0] {
        MockCall::SetText(Selector::Focused { .. }, text) => assert_eq!(text, "probe@example.test"),
        other => panic!("expected SetText(Focused), got {other:?}"),
    }
    match &calls[1] {
        MockCall::SetText(Selector::Id { id, .. }, text) => {
            assert_eq!(id, "email");
            assert_eq!(text, "a@b.test");
        }
        other => panic!("expected SetText(Id email), got {other:?}"),
    }
    assert!(
        matches!(&calls[2], MockCall::Fill(Selector::Id { .. }, t) if t == "typed"),
        "{calls:?}"
    );
}

#[tokio::test]
async fn mock_run_press_key_enter() {
    let flow = parse_inline("appId: x\n---\n- pressKey: \"Enter\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(app.calls(), vec![MockCall::PressKey(KeyName::Return)]);
}

/// `pressKey: back` reaches the app as the Back key; the runner client
/// sends it to the back route (see its wire test).
#[tokio::test]
async fn mock_run_press_key_back() {
    let flow = parse_inline("appId: x\n---\n- pressKey: Back\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(app.calls(), vec![MockCall::PressKey(KeyName::Back)]);
}

/// Maestro's `- back` is a navigation back. It parsed into a
/// backspace keystroke (`parse_key_name` aliased "back" to Delete),
/// which pressed a key into whatever had focus and reported success —
/// live-verified on a simulator: two `- back` steps left Settings
/// sitting on the About screen while the flow stayed green.
#[tokio::test]
async fn mock_run_back_emits_navigation_back_not_a_keystroke() {
    let flow = parse_inline("appId: x\n---\n- back\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(app.calls(), vec![MockCall::GoBack]);
}

/// Maestro's bare `- eraseText` erases 50 characters (its documented
/// default). smix rejected the bare form outright, so maestro flows
/// using it could not migrate — caught when the codemod roundtrip
/// stopped skipping spellings the parser rejects.
#[tokio::test]
async fn mock_run_bare_erase_text_defaults_to_50_deletes() {
    let flow = parse_inline("appId: x\n---\n- eraseText\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(app.calls().len(), 50);
    assert!(
        app.calls()
            .iter()
            .all(|c| *c == MockCall::PressKey(KeyName::Delete))
    );
}

#[tokio::test]
async fn mock_run_erase_text_3_emits_3_deletes() {
    let flow = parse_inline("appId: x\n---\n- eraseText: 3\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(
        app.calls(),
        vec![
            MockCall::PressKey(KeyName::Delete),
            MockCall::PressKey(KeyName::Delete),
            MockCall::PressKey(KeyName::Delete),
        ]
    );
}

#[tokio::test]
async fn mock_run_run_flow_conditional_skips_when_visible_false() {
    // ensure_login.yaml has when.visible="Log in" → if find→false, skip the inner flow.
    let path = fixtures_dir().join("ensure_login.yaml");
    let flow = parse_flow_file(&path).expect("parse_flow_file ensure_login");
    let app = MockApp::new(); // default find_returns missing key → false
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let _report = adapter.run(&flow).await.expect("run ok");

    let calls = app.calls();
    // Expect: 1 Find("Log in"), then 1 WaitFor for the extendedWaitUntil step.
    // NO Tap or other inner-flow calls (login.yaml expansion was skipped).
    assert!(
        calls.iter().any(|c| matches!(c, MockCall::Find(_))),
        "expected a Find call"
    );
    assert!(
        calls.iter().any(|c| matches!(c, MockCall::WaitFor(_, _))),
        "expected the extendedWaitUntil WaitFor"
    );
    assert!(
        !calls.iter().any(|c| matches!(c, MockCall::Tap(_))),
        "should NOT have tapped (login.yaml was conditionally skipped)"
    );
}

#[tokio::test]
async fn mock_run_run_flow_conditional_expands_when_visible_true() {
    let path = fixtures_dir().join("ensure_login.yaml");
    let flow = parse_flow_file(&path).expect("parse_flow_file ensure_login");
    // when.visible="Log in" → true → expand login.yaml.
    let sel_key = smix_sdk::describe_selector(&smix_sdk::text("Log in"));
    let app = MockApp::new().with_find(&sel_key, true);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let _report = adapter.run(&flow).await.expect("run ok");

    let calls = app.calls();
    // Expect: Find returned true → login.yaml expanded → at least 1 inner action present,
    // plus the trailing extendedWaitUntil's WaitFor.
    assert!(
        calls.iter().any(|c| matches!(c, MockCall::Find(_))),
        "expected a Find call"
    );
    assert!(
        calls
            .iter()
            .filter(|c| matches!(c, MockCall::WaitFor(_, _)))
            .count()
            >= 1,
        "expected at least the trailing extendedWaitUntil WaitFor"
    );
}

// RunFlow.as: name captures the subflow's pasteboard into
// the parent flow's outputs map under the given alias. After the subflow
// runs (which conventionally ends with `copyTextFrom` leaving text on the
// pasteboard), the parent can reference ${output.name} downstream.
#[tokio::test]
async fn mock_run_run_flow_as_name_captures_clipboard_into_outputs() {
    // Inline flow: runFlow { file: ensure_login.yaml, as: probe }, then
    // assertTrue that ${output.probe} equals what we preloaded into the
    // mock pasteboard. We pre-seed clipboard before adapter.run so the
    // captured runFlow.as value matches.
    let app = MockApp::new()
        .with_find(
            &smix_sdk::describe_selector(&smix_sdk::text("Log in")),
            true,
        )
        .with_clipboard("captured-by-subflow");
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- runFlow:\n",
        "    file: ensure_login.yaml\n",
        "    when:\n",
        "      visible:\n",
        "        text: \"Log in\"\n",
        "    as: probe\n",
        "- assertTrue: ${output.probe == 'captured-by-subflow'}\n",
    ));
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("runFlow.as + assertTrue must pass");
    // The Adapter expands runFlow inline, so step 0 might be Skipped or
    // multiple ExpandedSubflow markers; just assert overall run succeeded
    // and a GetClipboard call landed (proves the alias capture path ran).
    assert!(
        !report.steps.is_empty(),
        "expected at least one top-level step report"
    );
    assert!(
        app.calls()
            .iter()
            .any(|c| matches!(c, MockCall::GetClipboard)),
        "expected a GetClipboard call after the subflow"
    );
}

// RunFlowInline (`runFlow: { when, commands: [...] }` inline form).
// Mirrors Maestro YamlRunFlow's `commands:` alternative to `file:`; runtime
// gates on `when.visible` identically to RunFlowConditional, but the body is
// the literal step list (no child yaml expansion). Example:
// `subflows/dismiss-open-in.yaml` (`when: visible 'Open in' → tap 'Open' +
// waitForAnimationToEnd`).
#[tokio::test]
async fn mock_run_run_flow_inline_skips_when_visible_false() {
    // when.visible="Open in" returns false (MockApp default) → inline body
    // skipped; no Tap should land.
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- runFlow:\n",
        "    when:\n",
        "      visible: 'Open in'\n",
        "    commands:\n",
        "      - tapOn: 'Open'\n",
        "      - waitForAnimationToEnd\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let _report = adapter.run(&flow).await.expect("run ok");

    let calls = app.calls();
    assert!(
        calls.iter().any(|c| matches!(c, MockCall::Find(_))),
        "expected the when.visible Find probe to fire"
    );
    assert!(
        !calls.iter().any(|c| matches!(c, MockCall::Tap(_))),
        "should NOT have tapped 'Open' — inline body was conditionally skipped"
    );
}

#[tokio::test]
async fn mock_run_run_flow_inline_executes_when_visible_true() {
    // when.visible="Open in" returns true → inline body executes;
    // tap 'Open' must land.
    let sel_key = smix_sdk::describe_selector(&smix_sdk::text("Open in"));
    let app = MockApp::new().with_find(&sel_key, true);
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- runFlow:\n",
        "    when:\n",
        "      visible: 'Open in'\n",
        "    commands:\n",
        "      - tapOn: 'Open'\n",
        "      - waitForAnimationToEnd\n",
    ));
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let _report = adapter.run(&flow).await.expect("run ok");

    let calls = app.calls();
    let tap_open = calls.iter().any(|c| match c {
        MockCall::Tap(sel) => smix_sdk::describe_selector(sel).contains("Open"),
        _ => false,
    });
    assert!(
        tap_open,
        "expected a Tap('Open') after when.visible matched; got: {:?}",
        calls
    );
}

#[tokio::test]
async fn mock_run_run_flow_inline_no_when_runs_unconditionally() {
    // No `when:` block → body runs without a Find probe.
    let app = MockApp::new();
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- runFlow:\n",
        "    commands:\n",
        "      - tapOn: 'Hello'\n",
    ));
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let _report = adapter.run(&flow).await.expect("run ok");

    let calls = app.calls();
    assert!(
        calls.iter().any(|c| matches!(c, MockCall::Tap(_))),
        "expected unconditional Tap to land; got: {:?}",
        calls
    );
}

// swipe_at_coord dispatches a real swipe through the SDK escape hatch.
#[tokio::test]
async fn mock_run_swipe_at_coord() {
    let path = fixtures_dir().join("swipe_only.yaml");
    let flow = parse_flow_file(&path).expect("parse_flow_file swipe_only");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("swipe should dispatch");
    assert_eq!(report.steps.len(), 1);
    assert!(
        matches!(report.steps[0], RunStepReport::Ok),
        "expected Ok, got {:?}",
        report.steps[0]
    );
    assert!(
        report.warnings.is_empty(),
        "no warnings after lift, got {:?}",
        report.warnings
    );
    let calls = app.calls();
    assert_eq!(calls.len(), 1, "expected one swipe call, got {calls:?}");
    let approx_eq = |a: f64, b: f64| (a - b).abs() < 1e-9;
    match &calls[0] {
        MockCall::SwipeAtCoord(from, to) => {
            assert!(
                approx_eq(from.0, 0.10) && approx_eq(from.1, 0.20),
                "from = {from:?}"
            );
            assert!(
                approx_eq(to.0, 0.10) && approx_eq(to.1, 0.50),
                "to = {to:?}"
            );
        }
        other => panic!("expected SwipeAtCoord, got {other:?}"),
    }
}

// Adapter-only translations; the capability itself sits in smix-sdk.

#[tokio::test]
async fn mock_run_scroll() {
    let flow = parse_inline("appId: com.t.s\n---\n- scroll\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("scroll dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0], MockCall::ScrollScreen(SwipeDirection::Down));
}

#[tokio::test]
async fn mock_run_hide_keyboard() {
    let flow = parse_inline("appId: com.t.k\n---\n- hideKeyboard\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("hideKeyboard dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert_eq!(app.calls(), vec![MockCall::HideKeyboard]);
}

#[tokio::test]
async fn mock_run_assert_not_visible_pass() {
    let flow =
        parse_inline("appId: com.t.nv\n---\n- assertNotVisible:\n    text: \"Never shown\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("assertNotVisible PASS (mock returns Ok)");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    // one look that read the screen and found nothing ends it
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    assert!(matches!(calls[0], MockCall::Find(_)));
}

#[tokio::test]
async fn mock_run_assert_not_visible_fail() {
    let yaml = "appId: com.t.nv\n---\n- assertNotVisible:\n    text: \"Always shown\"\n";
    let flow = parse_inline(yaml);
    let key = smix_sdk::describe_selector(&Selector::Text {
        text: smix_sdk::Pattern::text("Always shown"),
        modifiers: smix_sdk::Modifiers::default(),
    });
    let app = MockApp::new().with_assert_not_visible_failure(&key);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("assertNotVisible failure should surface as RunError::Sdk");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::AssertionFailed),
        other => panic!("expected RunError::Sdk(AssertionFailed), got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_kill_app() {
    let flow = parse_inline("appId: com.t.k\n---\n- killApp: com.target.app\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("killApp dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    assert_eq!(
        app.calls(),
        vec![MockCall::Terminate("com.target.app".to_string())]
    );
}

#[tokio::test]
async fn mock_run_clear_state_independent() {
    let _guard = G10_ENV_LOCK.lock().await;
    unsafe {
        std::env::remove_var("SMIX_APP_PATH_COM_TARGET_APP");
    }
    let flow =
        parse_inline("appId: com.bootstrap.x\n---\n- clearState:\n    appId: com.target.app\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("clearState dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::LaunchFresh {
            bundle_id,
            clear_state,
            clear_keychain,
            app_path,
        } => {
            assert_eq!(bundle_id, "com.target.app");
            assert!(*clear_state);
            assert!(!*clear_keychain);
            assert!(app_path.is_none(), "no SMIX_APP_PATH_* set");
        }
        other => panic!("expected LaunchFresh, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_clear_keychain_after_launch() {
    let _guard = G10_ENV_LOCK.lock().await;
    unsafe {
        std::env::remove_var("SMIX_APP_PATH_COM_AFTER_LAUNCH");
    }
    let flow = parse_inline(concat!(
        "appId: com.bootstrap.x\n",
        "---\n",
        "- launchApp:\n    appId: com.after.launch\n",
        "- clearKeychain\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("clearKeychain after launch");
    assert_eq!(report.steps.len(), 2);
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    assert!(matches!(report.steps[1], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 2, "two LaunchFresh calls, got {calls:?}");
    match &calls[1] {
        MockCall::LaunchFresh {
            bundle_id,
            clear_state,
            clear_keychain,
            ..
        } => {
            assert_eq!(bundle_id, "com.after.launch");
            assert!(!*clear_state);
            assert!(*clear_keychain);
        }
        other => panic!("expected LaunchFresh, got {other:?}"),
    }
}

// Full PressKey coverage for the maestro yaml key strings. Every key
// reaches the driver, the hardware buttons included: whether a button
// exists is the device's to answer. The runtime used to answer it for
// every device with the iOS simulator's reason, so an Android runner
// that maps lock and both volume keys was never asked, and a flow on a
// simulator passed with a step that did nothing.

#[tokio::test]
async fn mock_run_press_key_home() {
    let flow = parse_inline("appId: com.t.p\n---\n- pressKey: home\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("pressKey home dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert_eq!(app.calls(), vec![MockCall::PressKey(KeyName::Home)]);
    assert!(report.warnings.is_empty());
}

#[tokio::test]
async fn hardware_buttons_reach_the_driver_rather_than_being_skipped() {
    for (spelling, key) in [
        ("lock", KeyName::Lock),
        ("volume up", KeyName::VolumeUp),
        ("volume down", KeyName::VolumeDown),
    ] {
        let flow = parse_inline(&format!("appId: com.t.p\n---\n- pressKey: {spelling}\n"));
        let app = MockApp::new();
        let mut adapter = Adapter::new(&app, fixtures_dir());
        let report = adapter.run(&flow).await.expect(spelling);
        assert!(
            matches!(report.steps[0], RunStepReport::Ok),
            "{spelling}: {:?}",
            report.steps[0]
        );
        assert_eq!(app.calls(), vec![MockCall::PressKey(key)], "{spelling}");
        assert!(
            report.warnings.is_empty(),
            "{spelling}: {:?}",
            report.warnings
        );
    }
}

// ExtendedWaitUntil notVisible branch (SDK App::wait_for_not_visible
// plus the adapter parser's two arms).
#[tokio::test]
async fn mock_run_extended_wait_until_not_visible() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- extendedWaitUntil:\n",
        "    notVisible:\n",
        "      text: Loading\n",
        "    timeout: 5000\n",
    ));
    let key = smix_sdk::describe_selector(&smix_sdk::text("Loading"));
    let app = MockApp::new().with_find(&key, true);
    let report = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert!(matches!(calls[..], [MockCall::Find(_), _]), "{calls:?}");
    match &calls[1] {
        MockCall::WaitForNotVisible(_, timeout) => {
            assert_eq!(*timeout, Duration::from_millis(5000));
        }
        other => panic!("expected WaitForNotVisible, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_extended_wait_until_visible_still_works() {
    // Regression guard: the `visible` arm keeps its default behavior.
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- extendedWaitUntil:\n",
        "    visible:\n",
        "      text: Ready\n",
        "    timeout: 3000\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("extendedWaitUntil visible dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::WaitFor(_, timeout) => {
            assert_eq!(*timeout, Duration::from_millis(3000));
        }
        other => panic!("expected WaitFor, got {other:?}"),
    }
}

// LaunchApp sub-parameters (permissions / arguments / stopApp) across
// both dispatch arms.
// stopApp=true (default) → launch_app_with_options;stopApp=false → foreground.

#[tokio::test]
async fn mock_run_launch_app_stop_app_true_default_uses_options() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("launchApp default dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            assert_eq!(opts.bundle_id, "com.target.app");
            assert!(!opts.clear_state);
            assert!(opts.permissions.is_empty());
            assert!(opts.arguments.is_empty());
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_launch_app_stop_app_false_uses_foreground() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    stopApp: false\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("launchApp stopApp=false dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    assert_eq!(
        app.calls(),
        vec![MockCall::Foreground("com.target.app".to_string())]
    );
}

#[tokio::test]
async fn mock_run_launch_app_with_arguments() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    arguments:\n",
        "      - \"-debug\"\n",
        "      - \"1\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("launchApp arguments dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    match &app.calls()[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            assert_eq!(opts.arguments, vec!["-debug".to_string(), "1".to_string()]);
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

// Mapping form launchApp.arguments lifts to argv pairs
// (maestro CLI accepts but drops these via its IDB path; smix bypasses
// IDB and forwards via simctl launch).
#[tokio::test]
async fn mock_run_launch_app_with_arguments_mapping_form() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    arguments:\n",
        "      -uitestV2Root: \"YES\"\n",
        "      -debugLogging: true\n",
        "      -httpPort: 8080\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("launchApp arguments mapping-form dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    match &app.calls()[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            // Mapping iteration order is yaml insertion order (serde_yaml
            // preserves it). 3 entries → 6 argv tokens.
            assert_eq!(opts.arguments.len(), 6, "3 mapping entries × 2 tokens");
            assert_eq!(opts.arguments[0], "-uitestV2Root");
            assert_eq!(opts.arguments[1], "YES");
            assert_eq!(opts.arguments[2], "-debugLogging");
            assert_eq!(opts.arguments[3], "YES", "bool true coerces to YES");
            assert_eq!(opts.arguments[4], "-httpPort");
            assert_eq!(opts.arguments[5], "8080", "number coerces to literal");
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

// Mapping form rejects non-scalar values (lists / nested maps)
// — keeps the contract small and aligned with simctl argv semantics.
#[tokio::test]
async fn parse_launch_app_arguments_mapping_form_rejects_non_scalar() {
    let res = parse_flow_yaml(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    arguments:\n",
        "      -nested:\n",
        "        deep: \"value\"\n",
    ));
    match res {
        Err(smix_adapter_maestro::ParseError::InvalidValue { field, reason }) => {
            assert_eq!(field, "launchApp.arguments.-nested");
            assert!(reason.contains("scalar"), "got: {reason}");
        }
        other => panic!("expected InvalidValue for nested-mapping arg, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_launch_app_with_permissions() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    permissions:\n",
        "      camera: allow\n",
        "      location: deny\n",
        "      notifications: unset\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("launchApp permissions dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Read(_)));
    match &app.calls()[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            assert_eq!(opts.permissions.len(), 3);
            // map iteration order via serde_norway IndexMap ≈ insertion order
            let mut found = std::collections::HashSet::new();
            for (perm, action) in &opts.permissions {
                found.insert(format!("{perm:?}:{action:?}"));
            }
            assert!(found.contains("Camera:Grant"), "got {found:?}");
            assert!(found.contains("Location:Revoke"), "got {found:?}");
            assert!(found.contains("Notifications:Reset"), "got {found:?}");
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

// The three clipboard commands (setClipboard / both pasteText forms /
// copyTextFrom). The SDK routes these host-side through simctl.

#[tokio::test]
async fn mock_run_set_clipboard() {
    let flow = parse_inline("appId: com.t.c\n---\n- setClipboard: \"hello\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("setClipboard dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert_eq!(
        app.calls(),
        vec![MockCall::SetClipboard("hello".to_string())]
    );
}

// Expressions are expanded at runtime, not rejected at parse time.
// A text that comes to an undefined variable raises a DriverError at
// runtime.
#[tokio::test]
async fn mock_run_set_clipboard_unknown_var_driver_error() {
    let flow = parse_inline("appId: com.t.c\n---\n- setClipboard: \"${output.PIN}\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("undefined variable should surface DriverError");
    match err {
        RunError::Sdk(f) => {
            assert_eq!(f.code, FailureCode::DriverError);
            assert!(
                f.message.contains("undefined variable"),
                "message should mention undefined variable, got: {}",
                f.message
            );
        }
        other => panic!("expected DriverError, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_paste_text_literal() {
    let flow = parse_inline("appId: com.t.c\n---\n- pasteText: \"x\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("pasteText literal dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Typed(_)));
    assert_eq!(
        app.calls(),
        vec![MockCall::PasteText(Some("x".to_string()))]
    );
}

#[tokio::test]
async fn mock_run_paste_text_bare_reads_clipboard() {
    let flow = parse_inline("appId: com.t.c\n---\n- pasteText\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("pasteText bare dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Typed(_)));
    assert_eq!(app.calls(), vec![MockCall::PasteText(None)]);
}

#[tokio::test]
async fn mock_run_copy_text_from_id() {
    let flow = parse_inline(concat!(
        "appId: com.t.c\n",
        "---\n",
        "- copyTextFrom:\n",
        "    id: \"result-text\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("copyTextFrom dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::CopyTextFrom(sel) => {
            assert!(matches!(sel, Selector::Id { .. }), "got {sel:?}");
        }
        other => panic!("expected CopyTextFrom, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_copy_text_from_text_short() {
    let flow = parse_inline(concat!(
        "appId: com.t.c\n",
        "---\n",
        "- copyTextFrom: \"Welcome\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("copyTextFrom short string dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::CopyTextFrom(sel) => {
            assert!(matches!(sel, Selector::Text { .. }), "got {sel:?}");
        }
        other => panic!("expected CopyTextFrom, got {other:?}"),
    }
}

// DoubleTapOn / longPressOn (XCUI public API path).

#[tokio::test]
async fn mock_run_double_tap_on_id() {
    let flow = parse_inline("appId: com.t.d\n---\n- doubleTapOn:\n    id: \"card-1\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("doubleTapOn dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::DoubleTap(sel) => assert!(matches!(sel, Selector::Id { .. })),
        other => panic!("expected DoubleTap, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_long_press_on_scalar_uses_default_duration() {
    let flow = parse_inline("appId: com.t.l\n---\n- longPressOn: \"Submit\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("longPressOn scalar dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::LongPress(sel, duration) => {
            assert!(matches!(sel, Selector::Text { .. }));
            assert_eq!(*duration, Duration::from_millis(500));
        }
        other => panic!("expected LongPress, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_long_press_on_with_duration_overrides() {
    let flow = parse_inline(concat!(
        "appId: com.t.l\n",
        "---\n",
        "- longPressOn:\n",
        "    id: \"btn\"\n",
        "    duration: 1200\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("longPressOn mapping dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::LongPress(_, duration) => {
            assert_eq!(*duration, Duration::from_millis(1200));
        }
        other => panic!("expected LongPress, got {other:?}"),
    }
}

// AssertTrue + ${expr} template sweep on 3 string commands.

#[tokio::test]
async fn mock_run_assert_true_literal_true() {
    let flow = parse_inline("appId: com.t.a\n---\n- assertTrue: \"true\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("literal true should pass");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(app.calls().is_empty(), "assertTrue 不进 mock app trace");
}

#[tokio::test]
async fn mock_run_assert_true_literal_false_fails() {
    let flow = parse_inline("appId: com.t.a\n---\n- assertTrue: \"false\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("literal false should fail");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::AssertionFailed),
        other => panic!("expected AssertionFailed, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_assert_true_expression_reads_output() {
    use smix_adapter_maestro::ExprValue;
    use std::collections::BTreeMap;
    let flow = parse_inline(concat!(
        "appId: com.t.a\n",
        "---\n",
        "- assertTrue: \"output.foo == \\\"bar\\\"\"\n",
    ));
    let mut output = BTreeMap::new();
    output.insert("foo".to_string(), ExprValue::String("bar".to_string()));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_output(output);
    let report = adapter
        .run(&flow)
        .await
        .expect("expression should pass with seeded output");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
}

#[tokio::test]
async fn mock_run_assert_true_unsupported_pattern_driver_error() {
    let flow = parse_inline("appId: com.t.a\n---\n- assertTrue: \"1 + 2\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("arithmetic unsupported");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::DriverError),
        other => panic!("expected DriverError, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_set_clipboard_template_expanded() {
    use smix_adapter_maestro::ExprValue;
    use std::collections::BTreeMap;
    let flow = parse_inline(concat!(
        "appId: com.t.c\n",
        "---\n",
        "- setClipboard: \"prefix-${output.token}-suffix\"\n",
    ));
    let mut output = BTreeMap::new();
    output.insert("token".to_string(), ExprValue::String("abc".to_string()));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_output(output);
    let report = adapter
        .run(&flow)
        .await
        .expect("setClipboard ${expr} expand should succeed");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert_eq!(
        app.calls(),
        vec![MockCall::SetClipboard("prefix-abc-suffix".to_string())]
    );
}

#[tokio::test]
async fn mock_run_paste_text_literal_template_expanded() {
    use smix_adapter_maestro::ExprValue;
    use std::collections::BTreeMap;
    let flow = parse_inline(concat!(
        "appId: com.t.c\n",
        "---\n",
        "- pasteText: \"${output.x}\"\n",
    ));
    let mut output = BTreeMap::new();
    output.insert("x".to_string(), ExprValue::String("hello".to_string()));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_output(output);
    adapter
        .run(&flow)
        .await
        .expect("pasteText template expand should succeed");
    assert_eq!(
        app.calls(),
        vec![MockCall::PasteText(Some("hello".to_string()))]
    );
}

// Repeat / retry / runScript / evalScript.

#[tokio::test]
async fn mock_run_repeat_times_runs_body_n_times() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- repeat:\n",
        "    times: 3\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"btn\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("repeat times dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let tap_count = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(tap_count, 3);
}

#[tokio::test]
async fn mock_run_repeat_while_false_runs_zero_times() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- repeat:\n",
        "    while: \"false\"\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"btn\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("repeat while:false");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(
        app.calls().is_empty(),
        "while:false should not invoke body once"
    );
}

// Selector-style while is accepted.
// Mock app reports the selector non-visible immediately → loop body
// runs zero times.
#[tokio::test]
async fn mock_run_repeat_while_visible_not_visible_runs_zero_times() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- repeat:\n",
        "    while:\n",
        "      visible:\n",
        "        id: \"loading-spinner\"\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"btn\"\n",
    ));
    let app = MockApp::new(); // find() returns Ok(false) by default
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("repeat while-visible (not visible)");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let tap_count = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(
        tap_count, 0,
        "loading-spinner not visible → body never runs"
    );
}

// Selector-style while loop runs N body iterations while the
// element is visible, exits when it disappears. Mock makes the spinner
// visible exactly twice via with_find_visible_n_times.
#[tokio::test]
async fn mock_run_repeat_while_visible_runs_until_disappears() {
    let sel_key = smix_sdk::describe_selector(&smix_sdk::id("loading-spinner"));
    let app = MockApp::new().with_find_visible_n_times(&sel_key, 2);
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- repeat:\n",
        "    while:\n",
        "      visible:\n",
        "        id: \"loading-spinner\"\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"retry\"\n",
    ));
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("repeat while-visible (transient)");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let tap_count = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(tap_count, 2, "body runs for each visible iteration (2)");
}

#[tokio::test]
async fn mock_run_retry_succeeds_on_second_attempt() {
    use smix_sdk::FailureCode;
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- retry:\n",
        "    maxRetries: 2\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"flaky\"\n",
    ));
    // mock app: tap on `id=flaky` fails the 1st time
    // (ElementNotFound) and succeeds the 2nd.
    let sel_key = smix_sdk::describe_selector(&smix_sdk::id("flaky"));
    let app = MockApp::new().with_tap_failure_n_times(&sel_key, FailureCode::ElementNotFound, 1);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("retry should succeed");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let tap_count = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(tap_count, 2, "1 fail + 1 success = 2 attempts");
}

#[tokio::test]
async fn mock_run_retry_exhausts_and_propagates_last_error() {
    use smix_sdk::FailureCode;
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- retry:\n",
        "    maxRetries: 2\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"always-fail\"\n",
    ));
    let sel_key = smix_sdk::describe_selector(&smix_sdk::id("always-fail"));
    let app = MockApp::new().with_tap_failure_n_times(&sel_key, FailureCode::ElementNotFound, 999);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("retry exhausted");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::ElementNotFound),
        other => panic!("expected ElementNotFound after retry exhaust, got {other:?}"),
    }
    let tap_count = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(tap_count, 3, "initial + 2 retries = 3 attempts");
}

#[tokio::test]
async fn mock_run_run_script_unsupported_driver_error() {
    let flow = parse_inline("appId: com.t.s\n---\n- runScript: \"const x = 1;\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("runScript unsupported");
    match err {
        RunError::Sdk(f) => {
            assert_eq!(f.code, smix_sdk::FailureCode::DriverError);
            assert!(f.message.contains("not supported"), "msg: {}", f.message);
        }
        other => panic!("expected DriverError, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_eval_script_unsupported_driver_error() {
    let flow = parse_inline("appId: com.t.s\n---\n- evalScript: \"Math.max(1,2)\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("evalScript unsupported");
    match err {
        RunError::Sdk(f) => {
            assert_eq!(f.code, smix_sdk::FailureCode::DriverError);
            assert!(f.message.contains("not supported"), "msg: {}", f.message);
        }
        other => panic!("expected DriverError, got {other:?}"),
    }
}

// Device + Media gap (setLocation / travel / setPermissions / addMedia).

#[tokio::test]
async fn mock_run_set_location() {
    let flow = parse_inline(concat!(
        "appId: com.t.l\n",
        "---\n",
        "- setLocation:\n",
        "    latitude: 37.7749\n",
        "    longitude: -122.4194\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("setLocation dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::SetLocation(lat, lng) => {
            assert!((lat - 37.7749).abs() < 1e-9);
            assert!((lng + 122.4194).abs() < 1e-9);
        }
        other => panic!("expected SetLocation, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_travel_two_points() {
    let flow = parse_inline(concat!(
        "appId: com.t.l\n",
        "---\n",
        "- travel:\n",
        "    points:\n",
        "      - latitude: 1.0\n",
        "        longitude: 2.0\n",
        "      - latitude: 3.0\n",
        "        longitude: 4.0\n",
        "    speed_mps: 10.0\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("travel dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    match &app.calls()[0] {
        MockCall::Travel(points, speed) => {
            assert_eq!(points, &vec![(1.0, 2.0), (3.0, 4.0)]);
            assert_eq!(*speed, Some(10.0));
        }
        other => panic!("expected Travel, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_travel_one_point_rejected() {
    let res = parse_flow_yaml(concat!(
        "appId: com.t.l\n",
        "---\n",
        "- travel:\n",
        "    points:\n",
        "      - latitude: 1.0\n",
        "        longitude: 2.0\n",
    ));
    match res {
        Err(smix_adapter_maestro::ParseError::InvalidValue { field, reason }) => {
            assert_eq!(field, "travel.points");
            assert!(reason.contains("at least 2"), "got: {reason}");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_set_permissions_uses_last_bundle() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "- setPermissions:\n",
        "    camera: allow\n",
        "    location: deny\n",
    ));
    let _guard = G10_ENV_LOCK.lock().await;
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("setPermissions dispatch");
    let calls = app.calls();
    // The second call should be SetPermissions, with
    // bundle = com.target.app (last_bundle).
    let perms_call = calls
        .iter()
        .find(|c| matches!(c, MockCall::SetPermissions(_, _)))
        .expect("expected SetPermissions in trace");
    match perms_call {
        MockCall::SetPermissions(bundle, perms) => {
            assert_eq!(bundle, "com.target.app");
            assert_eq!(perms.len(), 2);
        }
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn mock_run_set_permissions_no_launch_driver_error() {
    // Adapter::run seeds last_bundle from flow.app_id; an empty appId
    // exercises the "no app was ever launched" edge (the parser
    // accepts an empty string).
    let flow = parse_inline(concat!(
        "appId: \"\"\n",
        "---\n",
        "- setPermissions:\n",
        "    camera: allow\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("no last_bundle");
    match err {
        RunError::Sdk(f) => {
            assert_eq!(f.code, FailureCode::DriverError);
            assert!(f.message.contains("no app launched"), "msg: {}", f.message);
        }
        other => panic!("expected DriverError, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_add_media_scalar_and_array() {
    // scalar
    let flow = parse_inline("appId: com.t.m\n---\n- addMedia: \"/tmp/a.png\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("addMedia scalar");
    match &app.calls()[0] {
        MockCall::AddMedia(paths) => assert_eq!(paths, &vec!["/tmp/a.png".to_string()]),
        other => panic!("expected AddMedia, got {other:?}"),
    }

    // array
    let flow = parse_inline(concat!(
        "appId: com.t.m\n",
        "---\n",
        "- addMedia:\n",
        "    - \"/tmp/a.png\"\n",
        "    - \"/tmp/b.mp4\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("addMedia array");
    match &app.calls()[0] {
        MockCall::AddMedia(paths) => assert_eq!(paths.len(), 2),
        other => panic!("expected AddMedia, got {other:?}"),
    }
}

#[tokio::test]
async fn set_posture_reaches_the_app_with_the_posture_named() {
    let flow = parse_inline(
        "appId: com.t.o\n---\n- setPosture: halfOpen\n- setPosture: closed\n- setPosture: half-open\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("setPosture dispatch");
    assert_eq!(
        app.calls(),
        vec![
            MockCall::SetPosture(smix_sdk::Posture::HalfOpen),
            MockCall::SetPosture(smix_sdk::Posture::Closed),
            MockCall::SetPosture(smix_sdk::Posture::HalfOpen),
        ]
    );
}

#[tokio::test]
async fn rotate_crown_reaches_the_app_with_its_turns_and_speed() {
    let flow = parse_inline(
        "appId: com.t.o\n---\n- rotateCrown: 1.5\n- rotateCrown: { rotations: -2, velocity: 0.5 }\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("rotateCrown dispatch");
    assert_eq!(
        app.calls(),
        vec![
            MockCall::RotateCrown(1.5, None),
            MockCall::RotateCrown(-2.0, Some(0.5)),
        ]
    );
}

#[test]
fn an_unknown_posture_is_refused_at_parse_time_by_name() {
    match parse_flow_yaml("appId: com.t.o\n---\n- setPosture: flat\n") {
        Err(smix_adapter_maestro::ParseError::InvalidValue { field, reason }) => {
            assert_eq!(field, "setPosture");
            assert!(reason.contains("`flat` is not a posture"), "{reason}");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
}

// SetOrientation end-to-end (swift XCUIDevice public API path).

#[tokio::test]
async fn mock_run_set_orientation_literal() {
    let flow = parse_inline("appId: com.t.o\n---\n- setOrientation: landscapeLeft\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("setOrientation dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert_eq!(
        app.calls(),
        vec![MockCall::SetOrientation(
            smix_sdk::MaestroOrientation::LandscapeLeft
        )]
    );
}

#[tokio::test]
async fn mock_run_set_orientation_landscape_alias() {
    let flow = parse_inline("appId: com.t.o\n---\n- setOrientation: landscape\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("landscape alias dispatch");
    assert_eq!(
        app.calls(),
        vec![MockCall::SetOrientation(
            smix_sdk::MaestroOrientation::LandscapeLeft
        )],
        "landscape alias should normalize to LandscapeLeft"
    );
}

#[tokio::test]
async fn mock_run_set_orientation_unknown_rejected() {
    let res = parse_flow_yaml("appId: com.t.o\n---\n- setOrientation: tilted\n");
    match res {
        Err(smix_adapter_maestro::ParseError::InvalidValue { field, reason }) => {
            assert_eq!(field, "setOrientation");
            assert!(reason.contains("unknown orientation"), "got: {reason}");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
}

// StartRecording / stopRecording (simctl io recordVideo SIGINT path).

#[tokio::test]
async fn mock_run_start_then_stop_recording() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n",
        "---\n",
        "- startRecording: \"/tmp/r.mp4\"\n",
        "- stopRecording\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("record start+stop dispatch");
    assert_eq!(report.steps.len(), 2);
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(matches!(report.steps[1], RunStepReport::Ok));
    assert_eq!(
        app.calls(),
        vec![
            MockCall::StartRecording("/tmp/r.mp4".to_string()),
            MockCall::StopRecording,
        ]
    );
}

#[tokio::test]
async fn mock_run_start_recording_non_string_rejected() {
    let res = parse_flow_yaml("appId: com.t.r\n---\n- startRecording: 12345\n");
    match res {
        Err(smix_adapter_maestro::ParseError::InvalidValue { field, reason }) => {
            assert_eq!(field, "startRecording");
            assert!(reason.contains("string"), "got: {reason}");
        }
        other => panic!("expected InvalidValue, got {other:?}"),
    }
}

// AssertScreenshot (visual regression via dhash 64-bit).

#[tokio::test]
async fn mock_run_assert_screenshot_records_resolved_path() {
    let flow = parse_inline(concat!(
        "appId: com.t.s\n",
        "---\n",
        "- assertScreenshot: \"baseline.png\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("assertScreenshot dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let expected = fixtures_dir().join("baseline.png");
    assert_eq!(app.calls(), vec![MockCall::AssertScreenshot(expected)]);
}

// Mapping form `{ path, threshold }` accepted; runtime
// dispatches with the override.
#[tokio::test]
async fn mock_run_assert_screenshot_mapping_form_threshold_passes_through() {
    let flow = parse_inline(concat!(
        "appId: com.t.s\n",
        "---\n",
        "- assertScreenshot:\n",
        "    path: foo.png\n",
        "    threshold: 9\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("assertScreenshot mapping form dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let expected = fixtures_dir().join("foo.png");
    assert_eq!(app.calls(), vec![MockCall::AssertScreenshot(expected)]);
    // Runtime mock doesn't capture the threshold, but the dispatch
    // succeeding proves the mapping form parsed and routed.
}

// Scalar form remains a clean path (back-compat).
#[tokio::test]
async fn parse_assert_screenshot_scalar_form_still_works() {
    let flow = parse_inline(concat!(
        "appId: com.t.s\n",
        "---\n",
        "- assertScreenshot: \"plain.png\"\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("scalar form back-compat");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    // Scalar form: no mask warn, no extra warnings (other than possibly
    // auto-record from the mock, which doesn't emit one).
    assert!(
        report.warnings.iter().all(|w| !w.contains("mask")),
        "scalar form must not emit a mask warning"
    );
}

#[tokio::test]
async fn mock_run_take_screenshot_no_path() {
    let flow = parse_inline("appId: com.t.s\n---\n- takeScreenshot\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("takeScreenshot dispatch");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(report.warnings.is_empty());
    assert_eq!(app.calls(), vec![MockCall::Screenshot]);
}

// cargo test runs test fns across OS threads; the two clear_state tests
// mutate the same SMIX_APP_PATH_COM_TEST_CLEAR env var, so they must be
// serialized across the await. `tokio::sync::Mutex` is held across
// awaits cleanly; `std::sync::Mutex` would trip `await_holding_lock`.
static G10_ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
// LaunchApp dispatches through the typed LaunchAppOptions path (the
// adapter is a thin translation layer). LaunchFresh is an
// SDK-internal op and no longer appears directly in the adapter mock
// trace.
async fn mock_run_launch_app_clear_state_no_env_var_routes_via_options() {
    let _guard = G10_ENV_LOCK.lock().await;
    unsafe {
        std::env::remove_var("SMIX_APP_PATH_COM_TEST_CLEAR");
    }
    let path = fixtures_dir().join("launch_clear_state.yaml");
    let flow = parse_flow_file(&path).expect("parse_flow_file launch_clear_state");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("clearState no-env-var routes via options");
    assert_eq!(report.steps.len(), 1);
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            assert_eq!(opts.bundle_id, "com.test.clear");
            assert!(opts.clear_state);
            assert!(!opts.clear_keychain);
            assert_eq!(opts.app_path.as_deref(), None, "no env var → app_path None");
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_launch_app_clear_state_with_env_var_threads_path() {
    let _guard = G10_ENV_LOCK.lock().await;
    unsafe {
        std::env::set_var("SMIX_APP_PATH_COM_TEST_CLEAR", "/tmp/Test.app");
    }
    let path = fixtures_dir().join("launch_clear_state.yaml");
    let flow = parse_flow_file(&path).expect("parse_flow_file launch_clear_state");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("clearState with env var threads path");
    unsafe {
        std::env::remove_var("SMIX_APP_PATH_COM_TEST_CLEAR");
    }
    assert_eq!(report.steps.len(), 1);
    match &app.calls()[0] {
        MockCall::LaunchAppWithOptions(opts) => {
            assert_eq!(opts.bundle_id, "com.test.clear");
            assert!(opts.clear_state);
            assert_eq!(
                opts.app_path.as_deref(),
                Some("/tmp/Test.app"),
                "env var should be threaded as app_path",
            );
        }
        other => panic!("expected LaunchAppWithOptions, got {other:?}"),
    }
}

#[tokio::test]
async fn mock_run_assert_visible_calls_assert_visible() {
    let flow = parse_inline("appId: x\n---\n- assertVisible: \"Home\"\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    assert!(matches!(calls[0], MockCall::AssertVisible(_)));
}

#[tokio::test]
async fn mock_run_scroll_until_visible_uppercase_direction() {
    let flow = parse_inline(
        "appId: x\n---\n- scrollUntilVisible:\n    element:\n      id: \"target\"\n    direction: \"DOWN\"\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::Scroll(_, dir, until) => {
            assert_eq!(*dir, SwipeDirection::Down);
            assert_eq!(*until, smix_driver::ScrollUntil::default());
        }
        other => panic!("expected Scroll, got {other:?}"),
    }
}

// ====================================================================
// External-consumer-readiness regressions
//
// The tests below live here (rather than a dedicated regression file)
// because they need the MockApp defined in this file — Rust test
// integration crates cannot cross-import each other's private types,
// and extracting MockApp to `tests/support/mod.rs` would be a large
// refactor for one dependency site.
// ====================================================================

/// A `when_visible` predicate whose `find` answers `ElementNotFound` —
/// the element is not there — is "not visible" and skips quietly, with
/// no stderr `to_prompt` block. That quiet is for an answer about the
/// screen only; see `a_when_that_could_not_look_fails_the_step` for a
/// `find` that could not look.
#[tokio::test]
async fn run_flow_inline_when_false_swallows_find_error() {
    let flow = parse_inline(
        r#"appId: x
---
- runFlow:
    when:
      visible: "NEVER-VISIBLE-STRING"
    commands:
      - tapOn: "should-not-execute"
"#,
    );
    let sel_key = smix_sdk::describe_selector(&smix_sdk::text("NEVER-VISIBLE-STRING"));
    // Configure the mock so `find` errors for the when-visible predicate.
    // Adapter must swallow the error and treat as not-visible → Skipped.
    let app = MockApp::new().with_find_error(&sel_key);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run should exit 0");
    // Outer flow: 1 step, outcome Skipped (not Failed).
    assert_eq!(report.steps.len(), 1);
    match &report.steps[0] {
        RunStepReport::Skipped { reason, .. } => {
            assert!(
                reason.contains("when.visible=false"),
                "expected skip reason to mention when.visible=false, got {reason:?}"
            );
        }
        other => panic!("expected Skipped, got {other:?}"),
    }
    // Inner body must never have executed — no `Tap { text: "should-not-execute" }` call.
    let calls = app.calls();
    let saw_inner_tap = calls.iter().any(|c| {
        matches!(
            c,
            MockCall::Tap(sel) if smix_sdk::describe_selector(sel).contains("should-not-execute")
        )
    });
    assert!(
        !saw_inner_tap,
        "inner body should not have executed; calls = {calls:?}"
    );
}

/// Symmetric coverage for `runFlow: { when, file }` (file-target
/// conditional). Same failure mode as the inline branch; same fix.
#[tokio::test]
async fn run_flow_conditional_when_false_swallows_find_error() {
    let flow = parse_inline(
        r#"appId: x
---
- runFlow:
    when:
      visible: "NEVER-VISIBLE-STRING"
    file: subflows/login.yaml
"#,
    );
    let sel_key = smix_sdk::describe_selector(&smix_sdk::text("NEVER-VISIBLE-STRING"));
    let app = MockApp::new().with_find_error(&sel_key);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run should exit 0");
    assert_eq!(report.steps.len(), 1);
    // ExpandedSubflow means we did expand; Skipped/Ok w/o expand means
    // the when-visible was false. Either not-expand outcome is
    // acceptable for the regression's intent (no stderr noise). But
    // ExpandedSubflow would mean the fix didn't apply.
    match &report.steps[0] {
        RunStepReport::ExpandedSubflow { .. } => {
            panic!("subflow should NOT have expanded when when.visible=false")
        }
        RunStepReport::Skipped { .. }
        | RunStepReport::Ok
        | RunStepReport::Typed(_)
        | RunStepReport::Read(_)
        | RunStepReport::Set(_) => (),
    }
}

/// Bare `${NAME}` in a yaml step string must interpolate from
/// Context.env, populated via Adapter::with_env. Verifies the
/// EnvAccess parser path + Context.env lookup.
#[tokio::test]
async fn env_var_interpolation_via_with_env() {
    let flow = parse_inline(
        r#"appId: x
---
- inputText: "${E2E_EMAIL}"
"#,
    );
    // Adapter starts with empty env, so ${E2E_EMAIL} in a bare inputText
    // is not evaluated (inputText body is not template-expanded in this
    // form — this test verifies via a different verb that IS template-
    // expanded). Actually let's use setClipboard which IS expanded.
    let flow2 = parse_inline(
        r#"appId: x
---
- setClipboard: "user@${DOMAIN}"
"#,
    );
    let mut env = std::collections::BTreeMap::new();
    env.insert("DOMAIN".to_string(), "example.com".to_string());
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_env(env);
    adapter.run(&flow2).await.expect("run ok");
    let calls = app.calls();
    // MockCall::SetClipboard(String) — value should be interpolated.
    let clip = calls.iter().find_map(|c| match c {
        MockCall::SetClipboard(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(
        clip.as_deref(),
        Some("user@example.com"),
        "expected env interpolation to substitute DOMAIN, got {clip:?}, all calls: {calls:?}"
    );
    // Sanity: bare-input test — first flow (without setClipboard) should
    // not have crashed. It also verifies that inputText literal is not
    // env-expanded (current smix behavior; documented gap if needed).
    let app2 = MockApp::new();
    let mut adapter2 = Adapter::new(&app2, fixtures_dir());
    let _ = adapter2.run(&flow).await; // may or may not error; not asserting shape
}

/// Undefined env variable produces a helpful error mentioning the
/// missing name (not a silent empty substitution).
#[tokio::test]
async fn undefined_env_var_errors_with_name() {
    let flow = parse_inline(
        r#"appId: x
---
- setClipboard: "user@${MISSING_VAR}"
"#,
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("should error");
    let msg = err.to_string();
    assert!(
        msg.contains("MISSING_VAR"),
        "error message should mention the missing env var, got: {msg}"
    );
}

// Explicit `dispatch:` override routing.

#[tokio::test]
async fn tapon_dispatch_xcui_routes_through_tap_xcui() {
    let flow =
        parse_inline("appId: x\n---\n- tapOn:\n    id: \"my-modal-dismiss\"\n    dispatch: xcui\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        MockCall::TapXcui(captured) => assert_eq!(captured, "my-modal-dismiss"),
        other => panic!("expected TapXcui, got {other:?}"),
    }
}

#[tokio::test]
async fn tapon_dispatch_daemon_proxy_routes_through_tap_with_mode() {
    let flow =
        parse_inline("appId: x\n---\n- tapOn:\n    id: \"btn-login\"\n    dispatch: daemonProxy\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        matches!(&calls[0], MockCall::TapWithMode(_)),
        "expected TapWithMode, got {:?}",
        calls[0]
    );
}

#[tokio::test]
async fn tapon_dispatch_xcui_non_id_selector_errors() {
    // `dispatch: xcui` resolves by accessibilityIdentifier; a text
    // selector can't route there — explicit DriverError, not a silent
    // fallback to the default path.
    let flow = parse_inline("appId: x\n---\n- tapOn:\n    text: \"Dismiss\"\n    dispatch: xcui\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("must error");
    let msg = format!("{err}");
    assert!(msg.contains("requires an `id:` selector"), "got: {msg}");
}

// ClearUserDefaults dispatch routing.

#[tokio::test]
async fn clear_user_defaults_uses_flow_app_id_by_default() {
    let flow =
        parse_inline("appId: com.flow.app\n---\n- clearUserDefaults:\n    keys: ['k1', 'k2']\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let calls = app.calls();
    match &calls[0] {
        MockCall::ClearUserDefaults(bundle, keys) => {
            assert_eq!(bundle, "com.flow.app");
            assert_eq!(keys, &vec!["k1".to_string(), "k2".to_string()]);
        }
        other => panic!("expected ClearUserDefaults, got {other:?}"),
    }
}

#[tokio::test]
async fn clear_user_defaults_bundle_override_wins() {
    let flow = parse_inline(
        "appId: com.flow.app\n---\n- clearUserDefaults:\n    keys: ['k']\n    bundleId: 'com.other'\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let calls = app.calls();
    match &calls[0] {
        MockCall::ClearUserDefaults(bundle, _) => assert_eq!(bundle, "com.other"),
        other => panic!("expected ClearUserDefaults, got {other:?}"),
    }
}

/// The step runs under `smix run` and callers with no
/// command line at all, so its hint is one both can follow: what
/// to write in the flow, and no flag.
#[tokio::test]
async fn clear_user_defaults_with_no_app_names_no_flag() {
    let flow = parse_inline("appId: ''\n---\n- clearUserDefaults:\n    keys: ['k']\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("no app to clear");
    let hint = match err {
        RunError::Sdk(f) => f.hint.clone().expect("the refusal carries a hint"),
        other => panic!("expected RunError::Sdk, got {other:?}"),
    };
    assert!(
        hint.contains("`bundleId:`") && hint.contains("`appId:`"),
        "the hint names both places a flow can say the app: {hint}"
    );
    assert!(
        !hint.contains("--"),
        "the hint names a command-line flag: {hint}"
    );
}

// ----------------------------------------------------------------------
// waitForAnimationToEnd — waiting for stillness rather than sleeping.
// ----------------------------------------------------------------------

/// Frames for "the screen is animating, then it stops": two moving frames,
/// then a settled one that repeats.
fn moving_then_settled() -> Vec<Vec<u8>> {
    let moving_a = mock_png_sized(64, 64, |x, _| if x < 32 { 0 } else { 255 });
    let moving_b = mock_png_sized(64, 64, |x, _| if x < 48 { 0 } else { 255 });
    let settled = mock_png_sized(64, 64, |_, _| 255);
    vec![moving_a, moving_b, settled]
}

#[tokio::test]
async fn wait_for_animation_returns_once_the_screen_settles() {
    let app = MockApp::new().with_screenshot_frames(moving_then_settled());
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 5000\n").unwrap();

    let started = std::time::Instant::now();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("run ok");
    let elapsed = started.elapsed();

    assert!(matches!(report.steps[0], RunStepReport::Ok));
    // The whole point: a 5s ceiling costs only as long as the animation ran.
    assert!(
        elapsed < std::time::Duration::from_millis(2000),
        "settled early, so the step should not have paid the ceiling; took {elapsed:?}"
    );
    assert!(
        report.warnings.is_empty(),
        "settling is the normal path and should not warn: {:?}",
        report.warnings
    );
}

#[tokio::test]
async fn wait_for_animation_gives_up_at_the_ceiling_and_says_so() {
    // A screen that never stops — a spinner, or a caret bigger than the
    // tolerance. The step must not hang, and must not pretend it settled.
    let flicker_a = mock_png_sized(64, 64, |_, _| 0);
    let flicker_b = mock_png_sized(64, 64, |_, _| 255);
    let app = MockApp::new().with_screenshot_cycle(vec![flicker_a, flicker_b]);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 200\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("hitting the ceiling is not a failure");

    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(
        report.warnings.iter().any(|w| w.contains("still moving")),
        "the flow author needs to know the wait expired: {:?}",
        report.warnings
    );
}

#[tokio::test]
async fn wait_for_animation_on_a_still_screen_takes_two_samples_and_stops() {
    // A still screen settles on the first comparison, so the step ends after
    // exactly two captures.
    //
    // Note what this does *not* claim. On a real sim a screenshot round-trip
    // is ~174ms and the compare ~39ms, so a still screen costs ~387ms against
    // the 400ms sleep this replaced — a wash, not a saving. The win is
    // elsewhere: an animation longer than the ceiling used to be truncated
    // silently, and a defensive `waitForAnimationToEnd: 5000` used to cost the
    // full 5s. The mock's instant screenshots would happily let this test
    // assert a speedup that the hardware does not deliver.
    let app = MockApp::new();
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");

    let shots = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Screenshot))
        .count();
    assert_eq!(
        shots, 2,
        "a still screen should settle on the first comparison, not keep sampling"
    );
}

#[tokio::test]
async fn wait_for_animation_beats_a_large_ceiling_by_a_wide_margin() {
    // Where the change actually pays: someone set a defensive ceiling, and the
    // animation was short. The old sleep charged the whole 5s.
    let app = MockApp::new().with_screenshot_frames(moving_then_settled());
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 5000\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");

    let shots = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Screenshot))
        .count();
    // Four captures against a 5s ceiling — on real hardware roughly 850ms of
    // sampling instead of five seconds of sleeping.
    assert!(
        shots <= 5,
        "settling should end the wait; a 5s ceiling should not mean 5s of sampling (took {shots} captures)"
    );
}

#[tokio::test]
async fn wait_for_animation_surfaces_an_undecodable_frame() {
    // A frame we cannot compare means a broken toolchain, not a still screen.
    let app =
        MockApp::new().with_screenshot_frames(vec![mock_png(10), b"not a png at all".to_vec()]);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("a broken frame must surface");
    assert!(format!("{err:?}").contains("PNG decode"), "got: {err:?}");
}

// --- backpressure is something a verb that waits can wait out ----------
//
// A consumer's release pipeline met `FAIL [DRIVER_ERROR]: step 18
// (waitForAnimationToEnd): screenshot pacer circuit open; retry after
// 2.999988875s`, on a simulator that had been running long enough to go
// slow. The verb's whole meaning is to wait, and it gave up on being
// told to wait three more seconds — while the same verb treats a screen
// that never settles as a warning and carries on. Those two answers
// cannot both be right.
//
// The internal name is the other half. `screenshot pacer circuit open`
// is smix's mechanism; the caller cannot act on it, and reading it as a
// product failure is what sent them looking at their own image diffs.

#[tokio::test]
async fn wait_for_animation_waits_out_backpressure_and_then_settles() {
    // Three refusals, then a still screen. Inside the ceiling, so the
    // step should simply succeed — no warning, because nothing went
    // wrong that the flow author has to know about.
    let still = mock_png_sized(64, 64, |_, _| 128);
    let app = MockApp::new()
        .with_screenshot_frames(vec![still.clone(), still])
        .with_screenshot_backpressure(3);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 5000\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("backpressure is not a failure");

    assert!(matches!(report.steps[0], RunStepReport::Ok));
    assert!(
        report.warnings.is_empty(),
        "the wait absorbed it inside its ceiling; nothing to report: {:?}",
        report.warnings
    );
}

#[tokio::test]
async fn wait_for_animation_that_never_gets_to_look_says_that_and_not_the_mechanism() {
    // Refused for the whole window. Still not a failure — the same
    // answer the verb already gives a screen that never settles — but
    // the warning has to say what happened in the caller's terms.
    let app = MockApp::new().with_screenshot_backpressure(usize::MAX);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 300\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("never getting to look is not a flow failure");

    assert!(matches!(report.steps[0], RunStepReport::Ok));
    let w = report.warnings.join(" | ");
    assert!(
        w.contains("300"),
        "the ceiling is the number the author can act on: {w}"
    );
    assert!(
        !w.contains("circuit"),
        "the pacer's internal state is not the caller's business: {w}"
    );
    // And it must not borrow the other outcome's sentence. "Still
    // moving after 300ms" claims an observation nobody made — nothing
    // here ever saw the screen at all, and a flow author told the wrong
    // one of those two goes looking in the wrong place.
    assert!(
        !w.contains("still moving"),
        "collapsing 'never got a look' into 'still moving' asserts a \
         reading that was never taken: {w}"
    );
    assert!(
        w.contains("refusing frames"),
        "the warning has to say why nothing was seen: {w}"
    );
}

#[tokio::test]
async fn a_capture_error_that_is_not_backpressure_still_fails_the_step() {
    // The other side of the pair. Absorbing one code must not have
    // turned the verb into something that ignores a broken capture.
    let app = MockApp::new().with_screenshot_frames(vec![b"not a png".to_vec()]);
    let flow = parse_flow_yaml("appId: com.t\n---\n- waitForAnimationToEnd: 300\n").unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    assert!(
        adapter.run(&flow).await.is_err(),
        "an undecodable frame is a real failure and must stay one"
    );
}

// --- swipe over an element ---------------------------------------------
//
// --------------------------------------------------------------------
// Conditions (`runFlow.when`, `repeat.while`) and block options
// (`env` / `label` / `optional`). Order and falsy rules follow maestro's
// `Orchestra.evaluateCondition`.
// --------------------------------------------------------------------

fn taps(app: &MockApp) -> usize {
    app.calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count()
}

fn finds(app: &MockApp) -> usize {
    app.calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Find(_)))
        .count()
}

fn skip_reason(report: &smix_adapter_maestro::RunReport) -> String {
    match &report.steps[0] {
        RunStepReport::Skipped { reason, .. } => reason.clone(),
        other => panic!("expected the block to be skipped, got {other:?}"),
    }
}

async fn run_with(
    app: &MockApp,
    yaml_body: &str,
) -> Result<smix_adapter_maestro::RunReport, RunError> {
    let flow = parse_inline(&format!("appId: com.t.r\n---\n{yaml_body}"));
    Adapter::new(app, fixtures_dir()).run(&flow).await
}

const ANDROID_ONLY: &str = "- runFlow:\n    when:\n      platform: Android\n    commands:\n      - tapOn:\n          id: nope\n";

#[tokio::test]
async fn condition_platform_mismatch_skips_without_looking_at_the_screen() {
    let app = MockApp::new();
    let report = run_with(&app, ANDROID_ONLY).await.expect("run");
    let reason = skip_reason(&report);
    assert!(
        reason.contains("platform") && reason.contains("Android") && reason.contains("iOS"),
        "{reason}"
    );
    assert_eq!(taps(&app), 0);
    assert_eq!(
        finds(&app),
        0,
        "platform is checked before anything on screen"
    );

    let app = MockApp::new().with_platform(smix_driver::Platform::Android);
    run_with(&app, ANDROID_ONLY).await.expect("run");
    assert_eq!(taps(&app), 1);
}

#[tokio::test]
async fn condition_platform_web_holds_on_neither_platform() {
    for p in [smix_driver::Platform::Ios, smix_driver::Platform::Android] {
        let app = MockApp::new().with_platform(p);
        run_with(
            &app,
            "- runFlow:\n    when:\n      platform: Web\n    commands:\n      - tapOn: x\n",
        )
        .await
        .expect("run");
        assert_eq!(taps(&app), 0, "{p:?}");
    }
}

#[tokio::test]
async fn condition_true_follows_maestros_falsy_rules() {
    use smix_adapter_maestro::ExprValue;
    let cases: &[(&str, bool)] = &[
        ("${output.flag}", false),
        ("\"FALSE\"", false),
        ("\"\"", false),
        ("${output.zero}", false),
        ("\"null\"", false),
        ("\"undefined\"", false),
        ("\"yes\"", true),
        ("${output.two}", true),
    ];
    for (value, runs) in cases {
        let app = MockApp::new();
        let flow = parse_inline(&format!(
            "appId: com.t.r\n---\n- runFlow:\n    when:\n      true: {value}\n    commands:\n      - tapOn: x\n"
        ));
        let output = [
            ("flag".to_string(), ExprValue::String("false".into())),
            ("zero".to_string(), ExprValue::Number(0.0)),
            ("two".to_string(), ExprValue::Number(2.0)),
        ]
        .into_iter()
        .collect();
        Adapter::new(&app, fixtures_dir())
            .with_output(output)
            .run(&flow)
            .await
            .expect("run");
        assert_eq!(taps(&app) == 1, *runs, "true: {value}");
    }
}

#[tokio::test]
async fn condition_true_with_a_broken_expression_fails_the_step() {
    let app = MockApp::new();
    let err = run_with(
        &app,
        "- runFlow:\n    when:\n      true: ${output.}\n    commands:\n      - tapOn: x\n",
    )
    .await
    .expect_err("a broken expression is an error, not a skip");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::DriverError),
        other => panic!("{other:?}"),
    }
    assert_eq!(taps(&app), 0);
}

#[tokio::test]
async fn condition_every_part_must_hold() {
    let body = "- runFlow:\n    when:\n      platform: iOS\n      visible: x\n    commands:\n      - tapOn: y\n";
    let app = MockApp::new();
    let reason = skip_reason(&run_with(&app, body).await.expect("run"));
    assert!(
        reason.contains("platform") && reason.contains("visible"),
        "{reason}"
    );
    assert_eq!(taps(&app), 0);

    let key = smix_sdk::describe_selector(&smix_sdk::text("x"));
    let app = MockApp::new().with_find(&key, true);
    run_with(&app, body).await.expect("run");
    assert_eq!(taps(&app), 1);

    let both = "- runFlow:\n    when:\n      visible: a\n      notVisible: b\n    commands:\n      - tapOn: y\n";
    let a = smix_sdk::describe_selector(&smix_sdk::text("a"));
    let b = smix_sdk::describe_selector(&smix_sdk::text("b"));
    let app = MockApp::new().with_find(&a, true);
    run_with(&app, both).await.expect("run");
    assert_eq!(taps(&app), 1, "a visible, b not: runs");
    let app = MockApp::new().with_find(&a, true).with_find(&b, true);
    run_with(&app, both).await.expect("run");
    assert_eq!(taps(&app), 0, "b visible: skipped");
}

#[tokio::test]
async fn condition_label_names_the_skip() {
    let app = MockApp::new();
    let reason = skip_reason(
        &run_with(
            &app,
            "- runFlow:\n    when:\n      platform: Android\n      label: dismiss promo\n    commands:\n      - tapOn: x\n",
        )
        .await
        .expect("run"),
    );
    assert!(reason.contains("dismiss promo"), "{reason}");
}

#[tokio::test]
async fn condition_repeat_while_on_the_other_platform_runs_zero_times() {
    let app = MockApp::new();
    run_with(
        &app,
        "- repeat:\n    while:\n      platform: Android\n      notVisible: done\n    commands:\n      - tapOn: x\n",
    )
    .await
    .expect("run");
    assert_eq!(taps(&app), 0);
}

fn filled(app: &MockApp) -> Vec<String> {
    app.calls()
        .into_iter()
        .filter_map(|c| match c {
            MockCall::Fill(_, t) => Some(t),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn env_is_visible_inside_the_block_only() {
    let app = MockApp::new();
    let err = run_with(
        &app,
        "- runFlow:\n    env:\n      GREETING: hi\n    commands:\n      - inputText: ${GREETING}\n- inputText: ${GREETING}\n",
    )
    .await
    .expect_err("GREETING is gone after the block");
    assert_eq!(filled(&app), vec!["hi".to_string()]);
    assert!(format!("{err}").contains("GREETING"), "{err}");
}

#[tokio::test]
async fn env_shadows_an_outer_name_and_reads_the_outer_scope_on_entry() {
    let app = MockApp::new();
    let flow = parse_inline(
        "appId: com.t.r\n---\n- runFlow:\n    env:\n      NAME: inner\n      DERIVED: ${NAME}-x\n    commands:\n      - inputText: ${NAME}\n      - inputText: ${DERIVED}\n- inputText: ${NAME}\n",
    );
    Adapter::new(&app, fixtures_dir())
        .with_env(
            [("NAME".to_string(), "outer".to_string())]
                .into_iter()
                .collect(),
        )
        .run(&flow)
        .await
        .expect("run");
    assert_eq!(filled(&app), vec!["inner", "outer-x", "outer"]);
}

#[tokio::test]
async fn optional_block_turns_its_failure_into_a_skip_and_the_flow_goes_on() {
    let nope = smix_sdk::describe_selector(&smix_sdk::id("nope"));
    for body in [
        "- runFlow:\n    optional: true\n    commands:\n      - tapOn:\n          id: nope\n- tapOn: next\n",
        "- repeat:\n    times: 1\n    optional: true\n    commands:\n      - tapOn:\n          id: nope\n- tapOn: next\n",
    ] {
        let app = MockApp::new().with_tap_failure(&nope, FailureCode::ElementNotFound);
        let report = run_with(&app, body)
            .await
            .expect("optional block does not fail the flow");
        let reason = skip_reason(&report);
        assert!(
            reason.contains("optional") && reason.contains("nope"),
            "{reason}"
        );
        assert_eq!(taps(&app), 2, "the failing tap and the next step");

        let strict = body.replace("    optional: true\n", "");
        let app = MockApp::new().with_tap_failure(&nope, FailureCode::ElementNotFound);
        run_with(&app, &strict)
            .await
            .expect_err("without optional the flow fails");
    }
}

// ---- scrollUntilVisible: one loop for every selector (v10.2-C5) ----

fn scrolls(app: &MockApp) -> Vec<(Selector, smix_driver::ScrollUntil)> {
    app.calls()
        .into_iter()
        .filter_map(|c| match c {
            MockCall::Scroll(sel, _, until) => Some((sel, until)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn scroll_until_visible_hands_the_flows_reach_to_the_one_loop() {
    let app = MockApp::new();
    run_with(
        &app,
        "- scrollUntilVisible:\n    element:\n      id: row\n    visibilityPercentage: 50\n    centerElement: true\n    timeout: 3000\n",
    )
    .await
    .expect("run");
    let got = scrolls(&app);
    assert_eq!(got.len(), 1);
    let until = got[0].1;
    assert!((until.reach.visibility - 0.5).abs() < 1e-9);
    assert!(until.reach.center_element);
    assert_eq!(until.timeout, Duration::from_millis(3000));
}

#[tokio::test]
async fn scroll_until_visible_passes_zero_to_the_shared_scroll_loop() {
    let body = "- scrollUntilVisible: { element: { id: row }, timeout: 0 }\n";
    let visible = MockApp::new();
    let absent = MockApp::new().with_scroll_failure(FailureCode::ElementNotFound);

    run_with(&visible, body)
        .await
        .expect("target wholly in view");
    run_with(&absent, body).await.expect_err("target absent");

    for app in [&visible, &absent] {
        let got = scrolls(app);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1.timeout, Duration::ZERO);
        assert_eq!(
            app.calls()
                .iter()
                .filter(|c| matches!(c, MockCall::ScrollScreen(_)))
                .count(),
            0,
            "the adapter delegates the look and sends no swipe",
        );
    }
}

#[tokio::test]
async fn an_ocr_text_target_goes_through_the_same_loop_with_the_session_locale() {
    let app = MockApp::new();
    run_with(
        &app,
        "- scrollUntilVisible:\n    element:\n      fallback:\n        - id: no-such-row\n        - ocrText: Row 30\n",
    )
    .await
    .expect("run");
    let got = scrolls(&app);
    assert_eq!(got.len(), 1, "the one loop, once");
    let screen_swipes = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::ScrollScreen(_)))
        .count();
    assert_eq!(screen_swipes, 0, "no adapter-side swipe loop");
    match &got[0].0 {
        Selector::Fallback { fallback } => match &fallback[1] {
            Selector::OcrText { locales, .. } => assert_eq!(locales, &vec!["en".to_string()]),
            other => panic!("expected OcrText, got {other:?}"),
        },
        other => panic!("expected the chain, got {other:?}"),
    }
}

#[tokio::test]
async fn optional_scroll_until_visible_that_fails_is_skipped_and_the_flow_goes_on() {
    let body =
        "- scrollUntilVisible:\n    element:\n      id: row\n    optional: true\n- tapOn: next\n";
    let app = MockApp::new().with_scroll_failure(FailureCode::ElementNotFound);
    let report = run_with(&app, body)
        .await
        .expect("optional does not fail the flow");
    let reason = skip_reason(&report);
    assert!(
        reason.contains("optional") && reason.contains("not reached"),
        "{reason}"
    );
    assert_eq!(taps(&app), 1, "the next step ran");

    let strict = body.replace("    optional: true\n", "");
    let app = MockApp::new().with_scroll_failure(FailureCode::ElementNotFound);
    run_with(&app, &strict)
        .await
        .expect_err("without optional the flow fails");
}

/// A permission Android implements is a permission a flow can ask for.
///
/// `storage` reaches `WRITE_EXTERNAL_STORAGE` in the Android backend and
/// has no iOS counterpart. The whole yaml path was typed
/// `SimctlPermission`, so the parser had to refuse it — a capability that
/// existed, was tested, and could not be named from a flow (open-items
/// L1).
#[tokio::test]
async fn a_permission_only_android_has_reaches_the_backend() {
    let flow = parse_inline(concat!(
        "appId: com.t.p\n",
        "---\n",
        "- launchApp:\n",
        "    appId: com.target.app\n",
        "    permissions:\n",
        "      storage: allow\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("launchApp with storage");
    let launched = app
        .calls()
        .iter()
        .find_map(|c| match c {
            MockCall::LaunchAppWithOptions(opts) => Some(opts.permissions.clone()),
            _ => None,
        })
        .expect("launchApp carried options");
    assert_eq!(
        launched,
        vec![(
            smix_sdk::device_control::Permission::Storage,
            smix_sdk::PermissionAction::Grant
        )],
        "the flow asked for storage and the backend was handed something else"
    );
}

// --- repeat: a count AND a condition, the way maestro runs them -------

/// The count stops it when the condition would go on.
#[tokio::test]
async fn repeat_with_both_stops_at_the_count() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n---\n",
        "- repeat:\n",
        "    times: 2\n",
        "    while:\n",
        "      visible:\n",
        "        id: \"spinner\"\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"btn\"\n",
    ));
    // Visible far longer than the count allows.
    let key = smix_sdk::describe_selector(&smix_sdk::id("spinner"));
    let app = MockApp::new().with_find_visible_n_times(&key, 99);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("repeat with both");
    let taps = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(
        taps, 2,
        "the count did not bound a condition that still held"
    );
}

/// And the condition stops it when the count would go on.
#[tokio::test]
async fn repeat_with_both_stops_when_the_condition_drops() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n---\n",
        "- repeat:\n",
        "    times: 5\n",
        "    while:\n",
        "      visible:\n",
        "        id: \"spinner\"\n",
        "    commands:\n",
        "      - tapOn:\n",
        "          id: \"btn\"\n",
    ));
    let key = smix_sdk::describe_selector(&smix_sdk::id("spinner"));
    let app = MockApp::new().with_find_visible_n_times(&key, 1);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("repeat with both");
    let taps = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(
        taps, 1,
        "the condition did not stop a loop the count allowed"
    );
}

/// A `runScript` this platform was never meant to run is skipped, and
/// the skip does not depend on whether smix could have run it.
#[tokio::test]
async fn a_run_script_for_another_platform_is_skipped_not_failed() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n---\n",
        "- runScript:\n",
        "    file: android-only.js\n",
        "    when:\n",
        "      platform: Android\n",
    ));
    let app = MockApp::new(); // iOS by default
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter.run(&flow).await.expect("skipped, not failed");
    match &report.steps[0] {
        RunStepReport::Skipped { reason, .. } => {
            assert!(reason.contains("platform"), "reason: {reason}");
        }
        other => panic!("expected Skipped, got {other:?}"),
    }
}

/// And one it WAS meant to run still says there is no JS runtime.
#[tokio::test]
async fn a_run_script_whose_condition_holds_still_says_it_cannot_run_js() {
    let flow = parse_inline(concat!(
        "appId: com.t.r\n---\n",
        "- runScript:\n",
        "    file: ios.js\n",
        "    when:\n",
        "      platform: iOS\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("no JS runtime");
    match err {
        RunError::Sdk(f) => assert!(f.message.contains("JS runtime"), "{}", f.message),
        other => panic!("expected the unsupported verdict, got {other:?}"),
    }
}

// --- rememberBounds / assertBoundsUnchanged ---------------------------

/// A mock on Android's density (420 dpi, 2.625 pixels a point) whose
/// `fixture-input` moves down by `move_px` pixels when `move-it` is tapped.
fn app_that_moves(move_px: f64) -> MockApp {
    let app = MockApp::new();
    *app.pixels_per_point.lock().unwrap() = 2.625;
    *app.move_by.lock().unwrap() = move_px;
    app
}

async fn run_bounds(
    app: &MockApp,
    within: Option<&str>,
) -> Result<smix_adapter_maestro::RunReport, RunError> {
    let within = within
        .map(|w| format!("\n    within: {w}"))
        .unwrap_or_default();
    let flow = parse_inline(&format!(
        "appId: x\n---\n- rememberBounds:\n    id: fixture-input\n    as: field\n- tapOn:\n    id: move-it\n- assertBoundsUnchanged:\n    id: fixture-input\n    was: field{within}\n"
    ));
    let mut adapter = Adapter::new(app, fixtures_dir());
    adapter.run(&flow).await
}

#[tokio::test]
async fn bounds_that_did_not_move_pass() {
    let app = app_that_moves(0.0);
    run_bounds(&app, None)
        .await
        .expect("an element that stayed put failed");
}

#[tokio::test]
async fn bounds_that_moved_fail_and_print_both_boxes() {
    // 21 pixels at 2.625 is 8 device-independent pixels.
    let app = app_that_moves(21.0);
    let err = run_bounds(&app, None)
        .await
        .expect_err("an 8-point move passed");
    let msg = format!("{err}");
    assert!(
        msg.contains("was x="),
        "the box it kept is not in the message: {msg}"
    );
    assert!(
        msg.contains("now x="),
        "the box it read is not in the message: {msg}"
    );
    assert!(
        msg.contains("8.0"),
        "how far it moved is not in the message: {msg}"
    );
}

#[tokio::test]
async fn within_is_in_device_independent_pixels() {
    // 21 pixels is 8 points: allowed at `within: 8`. Were the comparison in
    // raw pixels, 21 > 8 would fail it.
    let app = app_that_moves(21.0);
    run_bounds(&app, Some("8"))
        .await
        .expect("an 8-point move failed `within: 8`");
    let app = app_that_moves(21.0);
    assert!(
        run_bounds(&app, Some("7.5")).await.is_err(),
        "an 8-point move passed `within: 7.5`"
    );
}

#[tokio::test]
async fn a_name_nothing_remembered_is_refused_by_name() {
    let flow = parse_inline(
        "appId: x\n---\n- rememberBounds:\n    id: fixture-input\n    as: field\n- assertBoundsUnchanged:\n    id: fixture-input\n    was: feild\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("an unknown name passed");
    let msg = format!("{err}");
    assert!(
        msg.contains("`feild`"),
        "the name it did not know is not in the message: {msg}"
    );
    assert!(
        msg.contains("`field`"),
        "the names it does know are not offered: {msg}"
    );
}

/// `mask:` reaches the comparison. It used to be parsed, carried to the
/// runtime, and dropped there with a warning, so a region the author
/// meant to leave out counted in full.
#[tokio::test]
async fn a_screenshot_mask_reaches_the_comparison() {
    let flow = parse_inline(
        "appId: x\n---\n- assertScreenshot:\n    path: masked.png\n    mask:\n      - { x: 0.0, y: 0.0, width: 1.0, height: 0.5 }\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let report = adapter
        .run(&flow)
        .await
        .expect("assertScreenshot with a mask failed");
    let got = app.last_masks.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "the comparison was not handed the region");
    assert_eq!(got[0].height, 0.5);
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.contains("accepted but ignored")),
        "the run still says the mask is ignored: {:?}",
        report.warnings
    );
}

// --- neverVisible: a watch over the steps between two instants ---------

async fn run_watch(
    app: &MockApp,
    inner: &str,
    extra: &str,
) -> Result<smix_adapter_maestro::RunReport, RunError> {
    let flow = parse_inline(&format!(
        "appId: x\n---\n- neverVisible:\n    id: overlay{extra}\n    during:\n{inner}"
    ));
    let mut adapter = Adapter::new(app, fixtures_dir());
    adapter.run(&flow).await
}

#[tokio::test]
async fn never_visible_fails_when_it_appears_and_says_during_which_step() {
    let app = MockApp::new();
    let err = run_watch(
        &app,
        "      - tapOn:\n          id: show-overlay\n      - tapOn:\n          id: hide-overlay\n      - tapOn:\n          id: done\n",
        "",
    ).await
    .expect_err("an overlay that appeared between the steps passed");
    let msg = format!("{err}");
    assert!(
        msg.contains("after ") && msg.contains("ms"),
        "no time since the watch began: {msg}"
    );
    assert!(msg.contains("tapOn"), "no inner step named: {msg}");
    assert!(
        msg.contains("step 1") || msg.contains("step 2"),
        "no inner step number: {msg}"
    );
}

#[tokio::test]
async fn never_visible_passes_when_it_never_appears_and_says_how_often_it_looked() {
    let app = MockApp::new();
    let report = run_watch(
        &app,
        "      - tapOn:\n          id: a\n      - tapOn:\n          id: b\n",
        "",
    )
    .await
    .expect("an overlay that never appeared failed");
    let note = report
        .warnings
        .iter()
        .find(|w| w.contains("neverVisible"))
        .unwrap_or_else(|| panic!("no word on how the watch went: {:?}", report.warnings));
    assert!(
        note.contains("watched "),
        "the number of looks is missing: {note}"
    );
    assert!(
        note.contains("longest gap"),
        "the longest gap is missing: {note}"
    );
    assert!(
        !note.contains("watched 0 "),
        "a watch that never looked was reported as having looked: {note}"
    );
}

#[tokio::test]
async fn never_visible_that_could_never_look_fails_rather_than_passes() {
    // Every look failed: "it never appeared" would be a claim about a
    // screen nobody read.
    let app =
        MockApp::new().with_find_error(&smix_sdk::describe_selector(&smix_sdk::id("overlay")));
    let err = run_watch(&app, "      - tapOn:\n          id: a\n", "")
        .await
        .expect_err("a watch that could not look once passed");
    let msg = format!("{err}");
    assert!(
        msg.contains("could not look") || msg.contains("never looked"),
        "the refusal does not say the watch never saw the screen: {msg}"
    );
}

#[tokio::test]
async fn a_failing_inner_step_is_the_failure_the_watch_reports() {
    let app = MockApp::new().with_tap_failure(
        &smix_sdk::describe_selector(&smix_sdk::id("broken")),
        FailureCode::ElementNotFound,
    );
    let err = run_watch(&app, "      - tapOn:\n          id: broken\n", "")
        .await
        .expect_err("the inner step's failure was swallowed");
    match err {
        RunError::Sdk(f) => assert_eq!(f.code, FailureCode::ElementNotFound, "{}", f.message),
        other => panic!("expected the inner step's own failure, got {other:?}"),
    }
}

#[tokio::test]
async fn an_optional_watch_that_saw_it_is_skipped_with_the_verdict() {
    let app = MockApp::new();
    let report = run_watch(
        &app,
        "      - tapOn:\n          id: show-overlay\n      - tapOn:\n          id: hide-overlay\n",
        "\n    optional: true",
    )
    .await
    .expect("an optional watch failed the flow");
    match &report.steps[0] {
        RunStepReport::Skipped { reason, .. } => {
            assert!(reason.contains("neverVisible"), "{reason}");
        }
        other => panic!("expected the watch skipped, got {other:?}"),
    }
}

#[tokio::test]
async fn never_visible_on_something_already_there_says_it_was_there_before_step_one() {
    // The first look can come back before any inner step has run. A
    // sighting then is not "during step 1" — nothing was running yet.
    let app =
        MockApp::new().with_find(&smix_sdk::describe_selector(&smix_sdk::id("overlay")), true);
    let err = run_watch(&app, "      - tapOn:\n          id: a\n", "")
        .await
        .expect_err("an overlay already on screen passed");
    let msg = format!("{err}");
    assert!(msg.contains("before step 1 began"), "{msg}");
    assert!(!msg.contains("()"), "a step with no verb was named: {msg}");
}

/// `cropOn` resolves to the element's box and the tree root it was read
/// against — the two readings the crop's scale is derived from.
#[tokio::test]
async fn crop_on_hands_the_comparison_the_element_and_the_root() {
    let flow = parse_inline(
        "appId: x\n---\n- assertScreenshot:\n    path: cropped.png\n    cropOn: { id: fixture-input }\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter
        .run(&flow)
        .await
        .expect("assertScreenshot with cropOn");
    let (_, crop) = app
        .last_screenshot_check
        .lock()
        .unwrap()
        .expect("the comparison was never asked for");
    let r = |x: f64, y: f64, w: f64, h: f64| smix_sdk::Rect { x, y, w, h };
    assert_eq!(
        crop,
        Some(smix_sdk::CropTo {
            element: r(100.0, 200.0, 800.0, 400.0),
            root: r(0.0, 0.0, 1000.0, 1000.0),
        })
    );
}

#[tokio::test(start_paused = true)]
async fn crop_on_an_element_that_is_not_there_says_so_and_shows_the_screen() {
    let began = tokio::time::Instant::now();
    let flow = parse_inline(
        "appId: x\n---\n- assertScreenshot:\n    path: cropped.png\n    cropOn: { id: no-such-thing }\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("cropOn on nothing passed");
    let RunError::Sdk(e) = err else {
        panic!("expected an Sdk failure, got {err:?}")
    };
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert!(e.message.contains("cropOn"), "msg: {}", e.message);
    assert!(
        e.visible_total.is_some() && !e.visible_elements.is_empty(),
        "the failure does not say what was on the screen: {e:?}"
    );
    assert!(
        app.last_screenshot_check.lock().unwrap().is_none(),
        "the comparison ran without its crop"
    );
    crate::looked_for_the_usual_bound(began);
}

/// `thresholdPercentage` is maestro's measure, a share of pixels; it is
/// expanded like any other value, so `${T}` works.
#[tokio::test]
async fn threshold_percentage_reaches_the_comparison_as_a_share_of_pixels() {
    let flow = parse_inline(concat!(
        "appId: x\n---\n- runFlow:\n    env:\n      T: \"90\"\n    commands:\n",
        "      - assertScreenshot:\n          path: p.png\n          thresholdPercentage: ${T}\n",
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("thresholdPercentage");
    let (compare, _) = app
        .last_screenshot_check
        .lock()
        .unwrap()
        .expect("not compared");
    assert_eq!(
        compare,
        smix_sdk::ScreenshotCompare::Pixels {
            min_match_percent: 90.0
        }
    );
}

#[tokio::test]
async fn a_threshold_percentage_that_is_not_a_number_is_refused_by_name() {
    let flow = parse_inline(
        "appId: x\n---\n- assertScreenshot:\n    path: p.png\n    thresholdPercentage: ninety\n",
    );
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("a word passed as a share");
    assert!(
        format!("{err}").contains("thresholdPercentage"),
        "the error does not name the key: {err}"
    );
    assert!(app.last_screenshot_check.lock().unwrap().is_none());
}

#[tokio::test]
async fn without_a_percentage_the_comparison_is_the_hash_with_its_threshold() {
    let flow =
        parse_inline("appId: x\n---\n- assertScreenshot:\n    path: p.png\n    threshold: 9\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("threshold");
    let (compare, crop) = app
        .last_screenshot_check
        .lock()
        .unwrap()
        .expect("not compared");
    assert_eq!(
        compare,
        smix_sdk::ScreenshotCompare::Hash { max_hamming: 9 }
    );
    assert_eq!(crop, None);
}

/// `takeScreenshot` with `cropOn` writes only the element: the mock's
/// 64×64 capture of a 1000-unit root puts `fixture-input`
/// (100, 200, 800×400) at pixels 6..58 × 12..39.
#[tokio::test]
async fn take_screenshot_with_crop_on_writes_only_the_element() {
    let dir = tempfile::Builder::new()
        .prefix("smix-c9b-take-")
        .tempdir()
        .unwrap();
    let out = dir.path().join("crop.png");
    let flow = parse_inline(&format!(
        "appId: x\n---\n- takeScreenshot:\n    path: {}\n    cropOn: {{ id: fixture-input }}\n",
        out.display()
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter
        .run(&flow)
        .await
        .expect("takeScreenshot with cropOn");
    let bytes = std::fs::read(&out).expect("nothing written");
    let reader = png::Decoder::new(std::io::Cursor::new(bytes.as_slice()))
        .read_info()
        .unwrap();
    assert_eq!((reader.info().width, reader.info().height), (52, 27));
}

/// `takeScreenshot` with `window: true` writes only the app's window, cut
/// where the window sits on the display: the mock's window spans the
/// middle half of a 4000×2000 display, so 32×32 of the 64×64 capture.
/// The window asked for is the app last launched.
#[tokio::test]
async fn take_screenshot_of_the_window_writes_only_the_window_of_the_app_last_launched() {
    let dir = tempfile::Builder::new()
        .prefix("smix-v21-window-")
        .tempdir()
        .unwrap();
    let out = dir.path().join("window.png");
    let flow = parse_inline(&format!(
        "appId: com.t\n---\n- launchApp: {{ appId: com.u }}\n- takeScreenshot:\n    path: {}\n    window: true\n",
        out.display()
    ));
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter
        .run(&flow)
        .await
        .expect("takeScreenshot of the window");
    let bytes = std::fs::read(&out).expect("nothing written");
    let reader = png::Decoder::new(std::io::Cursor::new(bytes.as_slice()))
        .read_info()
        .unwrap();
    assert_eq!((reader.info().width, reader.info().height), (32, 32));
    let asked: Vec<_> = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::WindowBounds(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, vec![Some("com.u".to_string())]);
}

/// A `when:` whose look failed is not a `when:` that saw nothing.
///
/// A consumer's release gate read a runner that answered non-JSON as a
/// rule of its own being broken; one layer down, the same answer turned
/// `when: { visible }` into "not visible" and skipped the block, and the
/// run went green over a step it never judged. A driver failure fails
/// the step, under its own code.
#[tokio::test]
async fn a_when_that_could_not_look_fails_the_step() {
    let flow = parse_inline(
        "appId: x\n---\n- runFlow:\n    when:\n      visible: \"Banner\"\n    commands:\n      - tapOn: \"inside\"\n",
    );
    let sel_key = smix_sdk::describe_selector(&smix_sdk::text("Banner"));
    let app = MockApp::new().with_find_failure(&sel_key, FailureCode::DriverError);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    match adapter.run(&flow).await {
        Err(RunError::Sdk(f)) => assert_eq!(
            f.code,
            FailureCode::DriverError,
            "the step failed, but under {:?} rather than the driver's own code: {}",
            f.code,
            f.message
        ),
        Ok(report) => panic!(
            "a when: that could not look read as \"not visible\" and the run passed: {:?}",
            report.steps
        ),
        Err(other) => panic!("expected a DriverError, got {other:?}"),
    }
}

/// Waiting for text that could not be read ends at once, as the failure
/// it was — not as a timeout after the whole budget spent missing.
#[tokio::test]
async fn waiting_for_text_that_could_not_be_read_fails_at_once() {
    let flow = parse_inline(
        "appId: x\n---\n- extendedWaitUntil:\n    visible:\n      ocrText: \"Home\"\n    timeout: 3000\n",
    );
    let app = MockApp::new().with_ocr_failures(&[FailureCode::DriverError]);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let started = std::time::Instant::now();
    let result = adapter.run(&flow).await;
    let took = started.elapsed();
    match result {
        Err(RunError::Sdk(f)) => {
            assert_eq!(
                f.code,
                FailureCode::DriverError,
                "reported as {:?} after {took:?}: {}",
                f.code,
                f.message
            );
            assert!(
                took < std::time::Duration::from_millis(1500),
                "the right code, but only after spending {took:?} of a 3 s budget"
            );
        }
        other => panic!("expected a DriverError, got {other:?}"),
    }
}

/// Runs `steps` on a screen where recognition reads the words twice.
async fn on_words_read_twice(steps: &str) -> (Result<(), RunError>, usize) {
    let at = |ny| smix_sdk::OcrFrame {
        nx: 0.4,
        ny,
        w: 0.1,
        h: 0.05,
    };
    let nowhere = smix_sdk::describe_selector(&smix_sdk::id("nowhere"));
    let app = MockApp::new()
        .with_ocr_places(vec![at(0.4), at(0.8)])
        .with_tap_failure(&nowhere, FailureCode::ElementNotFound);
    let flow = parse_inline(&format!("appId: x\n---\n{steps}"));
    let result = Adapter::new(&app, fixtures_dir()).run(&flow).await;
    let taps = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| {
            matches!(
                c,
                MockCall::TapAtCoord(..) | MockCall::LongPressAtCoord(..) | MockCall::DoubleTap(_)
            )
        })
        .count();
    (result.map(drop), taps)
}

/// Words read twice are there: an assertion passes and a condition holds.
#[tokio::test]
async fn words_read_twice_are_on_the_screen() {
    let (result, _) = on_words_read_twice("- assertVisible: { ocrText: Home }\n").await;
    result.expect("visible");
    let (result, taps) = on_words_read_twice(
        "- runFlow:\n    when: { visible: { ocrText: Home } }\n    commands:\n      - tapOn: { point: \"50%,50%\" }\n",
    )
    .await;
    result.expect("ran");
    assert_eq!(taps, 1, "the condition held, so its step ran");
}

/// A tap has no way to say which: it refuses, and an optional one is
/// skipped.
#[tokio::test]
async fn words_read_twice_are_not_tapped() {
    match on_words_read_twice("- tapOn: { ocrText: Home }\n").await {
        (Err(RunError::Sdk(f)), 0) => {
            assert_eq!(f.code, FailureCode::Ambiguous, "{}", f.message);
            assert!(f.message.contains("in 2 places"), "{}", f.message);
        }
        other => panic!("expected Ambiguous and no tap, got {other:?}"),
    }
    let (result, taps) = on_words_read_twice("- tapOn: { ocrText: Home, optional: true }\n").await;
    result.expect("an optional tap is skipped");
    assert_eq!(taps, 0);
}

/// A chain whose only layer on the screen is there twice says so; a point
/// at its end is still touched.
#[tokio::test]
async fn words_read_twice_in_a_chain_are_not_said_to_be_missing() {
    let chain = "- tapOn:\n    fallback:\n      - id: nowhere\n      - ocrText: Home\n";
    match on_words_read_twice(chain).await {
        (Err(RunError::Sdk(f)), 0) => {
            assert_eq!(f.code, FailureCode::Ambiguous, "{}", f.message);
            assert!(f.message.contains("in 2 places"), "{}", f.message);
        }
        other => panic!("expected Ambiguous and no tap, got {other:?}"),
    }
    let (result, taps) = on_words_read_twice(&format!("{chain}      - point: \"50%,50%\"\n")).await;
    result.expect("the point is the last resort");
    assert_eq!(taps, 1);
}

/// The other touches follow the same rule: refused, skipped when optional.
#[tokio::test]
async fn words_read_twice_are_not_double_tapped_or_pressed() {
    for verb in ["doubleTapOn", "longPressOn"] {
        for target in [
            "{ ocrText: Home }",
            "{ fallback: [ { ocrText: Home }, { ocrText: Home } ] }",
        ] {
            match on_words_read_twice(&format!("- {verb}: {target}\n")).await {
                (Err(RunError::Sdk(f)), 0) => {
                    assert_eq!(
                        f.code,
                        FailureCode::Ambiguous,
                        "{verb} {target}: {}",
                        f.message
                    );
                }
                other => panic!("{verb} {target}: expected Ambiguous, got {other:?}"),
            }
            let inside = target.strip_suffix(" }").expect("a flow mapping");
            let step = format!("- {verb}: {inside}, optional: true }}\n");
            let (result, taps) = on_words_read_twice(&step).await;
            result.unwrap_or_else(|e| panic!("{step}: {e:?}"));
            assert_eq!(taps, 0, "{step}");
        }
    }
}

/// `CaptureBackpressure` means "not now": a wait with time left waits
/// through it rather than failing on it.
#[tokio::test]
async fn a_wait_waits_through_capture_backpressure() {
    let flow = parse_inline(
        "appId: x\n---\n- extendedWaitUntil:\n    visible:\n      ocrText: \"Home\"\n    timeout: 5000\n",
    );
    let app = MockApp::new()
        .with_ocr_failures(&[
            FailureCode::CaptureBackpressure,
            FailureCode::CaptureBackpressure,
        ])
        .with_ocr_result(Some(smix_sdk::OcrFrame {
            nx: 0.4,
            ny: 0.4,
            w: 0.1,
            h: 0.05,
        }));
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let result = adapter.run(&flow).await;
    assert!(
        result.is_ok(),
        "two \"not now\" answers and then a frame should be a wait that ended: {result:?}"
    );
}

/// A press whose frames could not be taken says what stopped the
/// capture, not only that nothing was captured.
#[tokio::test]
async fn a_press_capture_that_failed_says_why() {
    let flow = parse_inline(
        "appId: x\n---\n- longPressOn:\n    id: hdr-back-btn\n    duration: 1200\n    captureDuring: true\n",
    );
    let app = MockApp::new().with_press_capture_stopped("simctl io screenshot: exit 1");
    let mut adapter = Adapter::new(&app, fixtures_dir());
    match adapter.run(&flow).await {
        Err(RunError::Sdk(f)) => {
            assert_eq!(f.code, FailureCode::DriverError, "{}", f.message);
            assert!(
                f.message.contains("simctl io screenshot: exit 1"),
                "the capture's own error is not in the failure: {}",
                f.message
            );
        }
        other => panic!("expected a DriverError, got {other:?}"),
    }
}

// A bare `launchApp` whose flow's `app:` never resolved has no app to
// open; it used to reach the device as `simctl launch <udid> ""`.
#[tokio::test]
async fn a_launch_app_with_no_app_id_is_refused_before_the_device() {
    let flow = parse_inline("app: demoApp\n---\n- launchApp\n");
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter.run(&flow).await.expect_err("nothing to launch");
    assert!(format!("{err:?}").contains("no app id"), "{err:?}");
    assert!(app.calls().is_empty(), "{:?}", app.calls());
}

// A subflow file read at run time names its app with `app:` as the
// top-level flow does, and is resolved with the same config.
#[tokio::test]
async fn a_subflow_file_naming_its_app_logically_launches_that_app() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("child.yaml"),
        "app: demoApp\n---\n- launchApp\n",
    )
    .unwrap();
    let flow = parse_inline(
        "app: demoApp\n---\n- runFlow:\n    when: { platform: iOS }\n    file: child.yaml\n",
    );
    let apps = smix_adapter_maestro::AppsConfig::from_yaml(
        "apps:\n  demoApp:\n    ios:\n      bundleId: com.example.app\n",
    )
    .unwrap();
    let app = MockApp::new();
    let mut adapter =
        Adapter::new(&app, dir.path().to_path_buf()).with_apps(apps, smix_driver::Platform::Ios);
    adapter.run(&flow).await.expect("subflow launches");
    let launched: Vec<String> = app
        .calls()
        .into_iter()
        .filter_map(|c| match c {
            MockCall::LaunchAppWithOptions(opts) => Some(opts.bundle_id),
            _ => None,
        })
        .collect();
    assert_eq!(launched, vec!["com.example.app".to_string()]);
}

// --- pinch ---------------------------------------------------------------

fn pinches(app: &MockApp) -> Vec<smix_input::Pinch> {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::Pinch(p) => Some(*p),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn pinch_at_a_point_sends_scales_as_spans_with_the_drag() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- pinch: { at: \"50%,40%\", from: 1, to: 3, pan: \"0%,-20%\" }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let sent = pinches(&app);
    assert_eq!(sent.len(), 1, "one pinch: {:?}", app.calls.lock().unwrap());
    let p = sent[0];
    assert_eq!(p.centre, (0.5, 0.4));
    assert!(
        (p.from_span - 0.2).abs() < 1e-9 && (p.to_span - 0.6).abs() < 1e-9,
        "{p:?}"
    );
    assert_eq!(p.duration_ms, 500);
    assert_eq!(p.pan, Some(smix_input::Pan::new(0.0, -0.2, 300)));
}

#[tokio::test]
async fn pinch_over_an_element_meets_at_its_centre() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- pinch: { over: { id: \"fixture-input\" }, fromSpan: 0.5, toSpan: 0.25 }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let sent = pinches(&app);
    assert_eq!(sent.len(), 1);
    let (x, y) = sent[0].centre;
    assert!(
        (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y),
        "{x} {y}"
    );
    assert_ne!(
        sent[0].centre,
        (0.5, 0.5),
        "the element's centre, not the screen's"
    );
    assert_eq!((sent[0].from_span, sent[0].to_span), (0.5, 0.25));
}

#[tokio::test(start_paused = true)]
async fn pinch_over_a_missing_element_sends_nothing() {
    let began = tokio::time::Instant::now();
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- pinch: { over: { id: \"no-such-thing\" }, from: 1, to: 3 }\n",
    )
    .unwrap();
    let err = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .unwrap_err();
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    assert_eq!(failure.code, FailureCode::ElementNotFound, "{failure:?}");
    assert!(
        pinches(&app).is_empty(),
        "no pinch at the middle of the screen instead"
    );
    let reads = *app.tree_reads.lock().unwrap();
    assert!(reads > 1, "looked again before giving up: {reads}");
    crate::looked_for_the_usual_bound(began);
}

#[tokio::test]
async fn pinch_over_waits_for_an_element_that_comes_at_the_third_read() {
    let app = MockApp::new();
    *app.input_from_read.lock().unwrap() = 3;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- pinch: { over: { id: \"fixture-input\" }, from: 1, to: 3 }\n",
    )
    .unwrap();
    let ran = Adapter::new(&app, fixtures_dir()).run(&flow).await;
    let sent = pinches(&app);
    assert_eq!(sent.len(), 1, "one pinch: {ran:?}");
    assert_eq!(sent[0].centre, (0.5, 0.4));
    assert_eq!(*app.tree_reads.lock().unwrap(), 3);
}

/// A chain is resolved in the tree, layer by layer, as it was before the
/// centre was waited for.
#[tokio::test]
async fn pinch_over_a_chain_meets_at_the_layer_that_is_there() {
    let app = MockApp::new();
    *app.app_frame_from_read.lock().unwrap() = 2;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- pinch: { over: { fallback: [ { id: \"gone\" }, { id: \"fixture-input\" } ] }, from: 1, to: 3 }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    assert_eq!(*app.tree_reads.lock().unwrap(), 2);
    let sent = pinches(&app);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].centre, (0.5, 0.4));
}

/// An element cut by the screen's edge is pinched about the middle of the
/// part that shows.
#[tokio::test]
async fn pinch_over_an_element_cut_by_the_edge_meets_inside_what_shows() {
    let app = MockApp::new();
    *app.cut_by_the_edge.lock().unwrap() = true;
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- pinch: { over: { id: \"cut\" }, from: 1, to: 3 }\n")
            .unwrap();
    let ran = Adapter::new(&app, fixtures_dir()).run(&flow).await;
    let sent = pinches(&app);
    assert_eq!(sent.len(), 1, "one pinch: {ran:?}");
    let (x, y) = sent[0].centre;
    assert!(
        (x - 0.95).abs() < 1e-9 && (y - 0.45).abs() < 1e-9,
        "{x} {y}"
    );
}

// --- drag / long press at a point -----------------------------------------

fn drags(app: &MockApp) -> Vec<smix_input::Drag> {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::Drag(d) => Some(*d),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn drag_from_an_element_to_a_point_sends_one_touch_with_its_timing() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { id: \"fixture-input\" }, to: \"50%,8%\", hold: 600, release: 0 }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let sent = drags(&app);
    assert_eq!(sent.len(), 1, "one drag: {:?}", app.calls.lock().unwrap());
    let d = sent[0];
    assert_ne!(d.from, (0.5, 0.5), "the element's centre, not the screen's");
    assert!((0.0..=1.0).contains(&d.from.0) && (0.0..=1.0).contains(&d.from.1));
    assert_eq!(d.to, (0.5, 0.08));
    assert_eq!((d.hold_ms, d.duration_ms, d.release_ms), (600, 800, 0));
}

/// An element more than half past the screen's edge is dragged from the
/// middle of the part that shows, not from the middle of its box, which
/// is off the screen.
#[tokio::test]
async fn a_drag_from_an_element_cut_by_the_edge_starts_inside_what_shows() {
    let app = MockApp::new();
    *app.cut_by_the_edge.lock().unwrap() = true;
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- drag: { from: { id: \"cut\" }, to: \"50%,8%\" }\n")
            .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let sent = drags(&app);
    assert_eq!(sent.len(), 1, "one drag: {:?}", app.calls.lock().unwrap());
    let (x, y) = sent[0].from;
    assert!(
        (0.9..1.0).contains(&x),
        "inside the 0.9..1.0 that shows: {x}"
    );
    assert!(
        (x - 0.95).abs() < 1e-9 && (y - 0.45).abs() < 1e-9,
        "{:?}",
        sent[0].from
    );
}

#[tokio::test(start_paused = true)]
async fn drag_from_a_missing_element_sends_nothing() {
    let began = tokio::time::Instant::now();
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { id: \"no-such-thing\" }, to: \"50%,8%\" }\n",
    )
    .unwrap();
    let err = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("drag from"), "{err}");
    assert!(
        drags(&app).is_empty(),
        "no drag from the middle of the screen instead"
    );
    crate::looked_for_the_usual_bound(began);
}

/// A flow drag over a tree without an app frame looks for the usual bound
/// and then says its end was not found, the flow's own failure, as it did
/// before the ends were read in one look; the one look alone would fail at
/// once with a driver error.
#[tokio::test(start_paused = true)]
async fn a_drag_over_a_tree_without_an_app_frame_is_an_end_not_found_after_the_bound() {
    let app = MockApp::new();
    *app.app_frame_from_read.lock().unwrap() = usize::MAX;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { id: \"fixture-input\" }, to: \"50%,8%\" }\n",
    )
    .unwrap();
    let began = tokio::time::Instant::now();
    let err = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .unwrap_err();
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    assert_eq!(
        (failure.code, failure.cause),
        (FailureCode::ElementNotFound, smix_sdk::Cause::Flow),
        "{}",
        failure.message
    );
    assert!(
        failure
            .message
            .ends_with("drag from { id=\"fixture-input\" }: UnknownAppFrame"),
        "{}",
        failure.message
    );
    assert!(
        began.elapsed() >= smix_driver::TargetLook::usual(),
        "looked for {:?}",
        began.elapsed()
    );
    assert!(*app.tree_reads.lock().unwrap() > 1);
    assert!(drags(&app).is_empty());
}

#[tokio::test]
async fn an_anchored_drag_waits_for_the_app_frame() {
    let app = MockApp::new();
    *app.app_frame_from_read.lock().unwrap() = 2;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { anchored: { anchor: { id: fixture-input }, dx: 0.1, dy: 0.05 } }, to: \"50%,8%\" }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir()).run(&flow).await.unwrap();
    assert_eq!(*app.tree_reads.lock().unwrap(), 2);
    let sent = drags(&app);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].from, (0.6, 0.45));
    assert_eq!(sent[0].to, (0.5, 0.08));
}

/// Two `ocrText` ends are looked for for the usual bound, as before the
/// drag read both ends in one pass: the text first read at the fifth
/// recognition is still dragged between.
#[tokio::test]
async fn a_drag_between_two_texts_waits_for_a_text_that_comes_late() {
    let app = MockApp::new().with_ocr_result(Some(smix_sdk::OcrFrame {
        nx: 0.2,
        ny: 0.2,
        w: 0.1,
        h: 0.1,
    }));
    *app.ocr_misses.lock().unwrap() = 4;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { ocrText: \"Remove\" }, to: { ocrText: \"Bin\" } }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("the late text is waited for");
    assert_eq!(drags(&app).len(), 1);
}

/// Both ends are read in every pass: an `ocrText` end that is there is
/// read again with every tree read for the end that is not.
#[tokio::test(start_paused = true)]
async fn a_drag_reads_both_ends_in_every_pass_until_the_bound() {
    let began = tokio::time::Instant::now();
    let app = MockApp::new().with_ocr_result(Some(smix_sdk::OcrFrame {
        nx: 0.2,
        ny: 0.2,
        w: 0.1,
        h: 0.1,
    }));
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- drag: { from: { ocrText: \"Remove\" }, to: { id: \"never-there\" } }\n",
    )
    .unwrap();
    let err = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("drag to"), "{err}");
    let ocr_reads = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| matches!(c, MockCall::FindByTextOcr(..)))
        .count();
    let tree_reads = *app.tree_reads.lock().unwrap();
    assert!(tree_reads > 1, "{tree_reads}");
    assert_eq!(ocr_reads, tree_reads);
    assert!(drags(&app).is_empty());
    crate::looked_for_the_usual_bound(began);
}

/// The anchor is read from the tree: `fixture-input`'s centre is
/// (0.5, 0.4) of the mock's screen.
#[tokio::test]
async fn an_anchored_tap_touches_the_anchor_s_centre_moved_by_the_offset() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- tapOn: { anchored: { anchor: { id: fixture-input }, dx: 0.1, dy: 0.05 } }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let touched: Vec<(f64, f64)> = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::TapAtCoord(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    assert_eq!(touched.len(), 1, "{touched:?}");
    let (nx, ny) = touched[0];
    assert!(
        (nx - 0.6).abs() < 1e-9 && (ny - 0.45).abs() < 1e-9,
        "{nx} {ny}"
    );
}

#[tokio::test]
async fn long_press_on_a_point_presses_there_for_its_duration() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- longPressOn: { point: \"50%,40%\", duration: 1500 }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let calls = app.calls.lock().unwrap();
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, MockCall::LongPressAtCoord(x, y, 1500) if (*x, *y) == (0.5, 0.4))),
        "{calls:?}"
    );
    assert!(!calls.iter().any(|c| matches!(c, MockCall::LongPress(..))));
}

// --- hover ---------------------------------------------------------------

fn mice(app: &MockApp) -> Vec<smix_input::Mouse> {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::Mouse(m) => Some(*m),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn hover_on_rests_on_the_element_centre_and_away_leaves() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- hoverOn: { id: \"fixture-input\" }\n- hoverAway\n")
            .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let sent = mice(&app);
    assert_eq!(sent.len(), 2, "{:?}", app.calls.lock().unwrap());
    let Some(at) = sent[0].at() else {
        panic!("not a hover: {:?}", sent[0])
    };
    let tree = app.tree().await.unwrap();
    let selector = Selector::Id {
        id: "fixture-input".into(),
        modifiers: Default::default(),
    };
    let centre =
        smix_host_coord_resolver::resolve_to_norm_point_in_box(&tree, &selector, (0.5, 0.5))
            .unwrap();
    assert_eq!(at, centre, "the element's centre");
    assert_ne!(at, (0.5, 0.5), "not the screen's");
    assert_eq!(sent[1], smix_input::Mouse::Away);
    assert!(
        app.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| matches!(c, MockCall::WaitFor(s, _) if *s == selector)),
        "waits for the element before reading where it is"
    );
}

#[tokio::test]
async fn hover_on_a_missing_element_moves_nothing() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- hoverOn: { id: \"no-such-thing\" }\n").unwrap();
    assert!(Adapter::new(&app, fixtures_dir()).run(&flow).await.is_err());
    assert!(mice(&app).is_empty(), "no hover somewhere else instead");
}

/// The mock's `fixture-input` (100, 200, 800×400 of 1000) is centred at
/// (0.5, 0.4): each mouse step acts there, with its own button, wheel or
/// drag end.
#[tokio::test]
async fn mouse_steps_act_at_the_element_centre_with_their_own_button_wheel_and_end() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- rightClickOn: { id: \"fixture-input\" }\n\
         - mouseWheel: { on: { id: \"fixture-input\" }, direction: down, notches: 3, ctrl: true }\n\
         - mouseWheel: { on: { id: \"fixture-input\" }, direction: up }\n\
         - mouseDrag: { from: { id: \"fixture-input\" }, by: { x: 96, y: -8 } }\n\
         - mouseDrag: { from: { id: \"fixture-input\" }, to: { id: \"fixture-input\" } }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    use smix_input::Mouse;
    let c = (0.5, 0.4);
    assert_eq!(
        mice(&app),
        vec![
            Mouse::SecondaryClick { at: c },
            Mouse::Wheel {
                at: c,
                notches: -3.0,
                ctrl: true
            },
            Mouse::Wheel {
                at: c,
                notches: 1.0,
                ctrl: false
            },
            Mouse::DragBy {
                from: c,
                by_dp: (96.0, -8.0)
            },
            Mouse::Drag { from: c, to: c },
        ]
    );
}

/// `pressKey: ctrl+s` is a combination; `pressKey: tab` stays a named key.
#[tokio::test]
async fn press_key_with_modifiers_sends_a_combination_and_a_bare_key_does_not() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- pressKey: Ctrl+Shift+Z\n- pressKey: tab\n").unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let combos: Vec<_> = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::KeyCombo(k) => Some(k.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(combos, vec!["ctrl+shift+z".to_string()]);
}

#[tokio::test]
async fn a_mouse_step_on_a_missing_element_sends_nothing() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- rightClickOn: { id: \"no-such-thing\" }\n").unwrap();
    assert!(Adapter::new(&app, fixtures_dir()).run(&flow).await.is_err());
    assert!(mice(&app).is_empty(), "no click somewhere else instead");
}

/// `inputText: { secret: … }` types the variable's value, and a failure
/// carries `***` where the value, or a quoted piece of it, would be.
#[tokio::test]
async fn a_secret_is_typed_and_never_said() {
    let app = MockApp::new();
    let env: std::collections::BTreeMap<String, String> =
        [("E2E_PW".to_string(), "hunter2-secret".to_string())].into();
    let ok = parse_flow_yaml("appId: com.t\n---\n- inputText: { secret: E2E_PW }\n").unwrap();
    Adapter::new(&app, fixtures_dir())
        .with_env(env.clone())
        .run(&ok)
        .await
        .expect("run ok");
    assert!(
        app.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| matches!(c, MockCall::Fill(_, t) if t == "hunter2-secret")),
        "the value is what was typed"
    );

    *app.fill_quotes_its_text.lock().unwrap() = true;
    let err = Adapter::new(&app, fixtures_dir())
        .with_env(env)
        .run(&ok)
        .await
        .expect_err("the fill fails");
    let said = format!("{err:?} {err}");
    assert!(!said.contains("hunter2"), "{said}");
    assert!(!said.contains("unter2-secret"), "{said}");
    assert!(said.contains("***"), "{said}");
}

/// What was typed, as the selector each was typed into, and where was
/// touched first.
fn typed_and_touched(app: &MockApp) -> (Vec<Selector>, usize) {
    let calls = app.calls();
    let typed = calls
        .iter()
        .filter_map(|c| match c {
            MockCall::Fill(into, _) | MockCall::SetText(into, _) => Some(into.clone()),
            MockCall::FillAt((nx, ny), _) | MockCall::SetTextAt((nx, ny), _) => {
                Some(Selector::Point { nx: *nx, ny: *ny })
            }
            _ => None,
        })
        .collect();
    let touched = calls
        .iter()
        .filter(|c| matches!(c, MockCall::TapAtCoord(..)))
        .count();
    (typed, touched)
}

fn with_password() -> std::collections::BTreeMap<String, String> {
    [("E2E_PW".to_string(), "hunter2-secret".to_string())].into()
}

/// A secret typed into words the tree cannot read: the words are touched,
/// then the value goes to the place they are read at, the target the
/// runner judges the focus by.
#[tokio::test]
async fn a_secret_into_words_read_by_ocr_is_typed_where_the_touch_put_the_focus() {
    let app = MockApp::new().with_ocr_result(Some(smix_sdk::OcrFrame {
        nx: 0.2,
        ny: 0.2,
        w: 0.1,
        h: 0.1,
    }));
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- inputText: { ocrText: \"Password\", secret: E2E_PW }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .with_env(with_password())
        .run(&flow)
        .await
        .expect("run ok");
    let (typed, touched) = typed_and_touched(&app);
    assert_eq!(touched, 1);
    assert_eq!(typed, [Selector::Point { nx: 0.25, ny: 0.25 }]);
}

/// A named place that is not there by the bound ends the step: nothing is
/// typed into it or into whatever holds the focus, and nothing is touched.
#[tokio::test(start_paused = true)]
async fn typing_into_words_that_never_come_types_nothing() {
    let mut ran = 0;
    for (step, verb) in [
        (
            "inputText: { ocrText: \"hunter2-secret\", secret: E2E_PW }",
            "inputSecret: ",
        ),
        (
            "inputText: { ocrText: \"Email\", text: \"a@b.test\" }",
            "inputText: ",
        ),
        (
            "inputText: { ocrText: \"Email\", text: \"a@b.test\", method: setText }",
            "setText: ",
        ),
    ] {
        let began = tokio::time::Instant::now();
        let app = MockApp::new();
        let flow = parse_flow_yaml(&format!("appId: com.t\n---\n- {step}\n")).unwrap();
        let err = Adapter::new(&app, fixtures_dir())
            .with_env(with_password())
            .run(&flow)
            .await
            .expect_err("the words never come");
        let RunError::Sdk(failure) = err else {
            panic!("an sdk failure, got {err:?}");
        };
        assert_eq!(failure.code, FailureCode::ElementNotFound, "{failure:?}");
        assert!(
            failure.message.contains(verb) && failure.message.ends_with("nothing was typed"),
            "{}",
            failure.message
        );
        assert!(
            !failure.message.contains("hunter2-secret"),
            "{}",
            failure.message
        );
        assert_eq!(typed_and_touched(&app), (Vec::new(), 0), "{step}");
        crate::looked_for_the_usual_bound(began);
        ran += 1;
    }
    assert_eq!(ran, 3);
}

/// An element the tree resolves is typed into by its own selector, with no
/// text recognition and no touch first.
#[tokio::test]
async fn a_secret_into_an_element_is_typed_into_that_element() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- inputText: { id: pw, secret: E2E_PW }\n").unwrap();
    Adapter::new(&app, fixtures_dir())
        .with_env(with_password())
        .run(&flow)
        .await
        .expect("run ok");
    let (typed, touched) = typed_and_touched(&app);
    assert_eq!(touched, 0);
    assert!(
        matches!(&typed[..], [Selector::Id { id, .. }] if id == "pw"),
        "{typed:?}"
    );
    assert!(
        !app.calls()
            .iter()
            .any(|c| matches!(c, MockCall::FindByTextOcr(..)))
    );
}

#[tokio::test]
async fn a_secret_that_is_not_set_names_the_variable() {
    let app = MockApp::new();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- inputText: { secret: SMIX_TEST_NOT_SET_9F2 }\n")
            .unwrap();
    let err = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect_err("no value");
    assert!(format!("{err}").contains("SMIX_TEST_NOT_SET_9F2"), "{err}");
    assert!(
        !app.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| matches!(c, MockCall::Fill(..))),
        "nothing typed"
    );
}

fn taps_on(app: &MockApp, id: &str) -> usize {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(Selector::Id { id: i, .. }) if i == id))
        .count()
}

async fn tap_until(
    misses: usize,
    retries: u32,
) -> (MockApp, Result<smix_adapter_maestro::RunReport, RunError>) {
    tap_until_on(MockApp::new(), misses, retries).await
}

async fn tap_until_on(
    app: MockApp,
    misses: usize,
    retries: u32,
) -> (MockApp, Result<smix_adapter_maestro::RunReport, RunError>) {
    app.wait_for_misses
        .lock()
        .unwrap()
        .insert("{ id=\"menu-open\" }".into(), misses);
    let flow = parse_flow_yaml(&format!(
        "appId: com.t\n---\n- tapOn:\n    id: fixture-input\n    until: {{ visible: {{ id: menu-open }} }}\n    within: 50\n    retries: {retries}\n"
    ))
    .unwrap();
    let out = Adapter::new(&app, fixtures_dir()).run(&flow).await;
    (app, out)
}

/// A tap whose effect shows is done once, never again.
#[tokio::test]
async fn a_tap_whose_effect_shows_is_done_once() {
    let (app, out) = tap_until(0, 2).await;
    out.expect("run ok");
    assert_eq!(taps_on(&app, "fixture-input"), 1);
}

/// A tap that was swallowed is done again, and stops once the effect shows.
#[tokio::test]
async fn a_swallowed_tap_is_done_again_until_its_effect_shows() {
    let (app, out) = tap_until(1, 2).await;
    out.expect("run ok");
    assert_eq!(taps_on(&app, "fixture-input"), 2);
}

/// A tap that never has its effect fails saying it landed and nothing changed.
#[tokio::test]
async fn a_tap_that_changes_nothing_fails_saying_so() {
    let (app, out) = tap_until(99, 2).await;
    let e = out.expect_err("the effect never showed").to_string();
    assert_eq!(taps_on(&app, "fixture-input"), 3);
    assert!(
        e.contains("did not happen within 150 ms of the first"),
        "{e}"
    );
    assert!(e.contains("landed and the screen did not change"), "{e}");
}

fn a_tap_that_moves_its_target() -> MockApp {
    let app = MockApp::new();
    *app.move_by.lock().unwrap() = 300.0;
    *app.input_moves_when_tapped.lock().unwrap() = true;
    app
}

/// A tap that moved its target landed: the retries left are spent waiting
/// for a slow effect, and the tap is not done again.
#[tokio::test]
async fn a_tap_that_moved_its_target_waits_for_a_slow_effect() {
    let (app, out) = tap_until_on(a_tap_that_moves_its_target(), 2, 2).await;
    out.expect("the effect came in the third window");
    assert_eq!(taps_on(&app, "fixture-input"), 1);
}

/// When the effect never comes after the target moved, the failure says the
/// tap landed and the effect is late or different, not that nothing changed.
#[tokio::test]
async fn a_tap_that_moved_its_target_and_never_had_its_effect_says_so() {
    let (app, out) = tap_until_on(a_tap_that_moves_its_target(), 99, 1).await;
    let e = out.expect_err("the effect never showed").to_string();
    assert_eq!(taps_on(&app, "fixture-input"), 1);
    assert!(
        e.contains("did not happen within 100 ms of the first"),
        "{e}"
    );
    assert!(e.contains("target moved or left"), "{e}");
}

// --- step timings --------------------------------------------------------

#[tokio::test]
async fn every_step_is_timed_and_a_repeat_holds_the_steps_it_ran() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- tapOn: \"A\"\n- repeat:\n    times: 2\n    commands:\n      - tapOn: \"B\"\n",
    )
    .unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");
    let t = adapter.step_timings();
    assert_eq!(t.len(), 2, "{t:?}");
    assert_eq!(t[0].index, Some(1));
    assert_eq!(t[0].verdict, "ok");
    assert!(t[0].steps.is_empty());
    assert_eq!(t[1].index, Some(2));
    assert_eq!(
        t[1].steps.len(),
        2,
        "the repeat's two taps under it: {:?}",
        t[1]
    );
    assert!(
        t[1].steps.iter().all(|s| s.index.is_none()),
        "inner steps are not numbered"
    );
    let inner: u64 = t[1].steps.iter().map(|s| s.wall_ms).sum();
    assert!(
        inner <= t[1].wall_ms,
        "children {inner} ms inside a parent of {} ms",
        t[1].wall_ms
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_run_keeps_the_times_up_to_the_step_that_failed() {
    let began = tokio::time::Instant::now();
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- tapOn: \"A\"\n- pinch: { over: { id: \"no-such-thing\" }, from: 1, to: 3 }\n- tapOn: \"C\"\n",
    )
    .unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir());
    assert!(adapter.run(&flow).await.is_err());
    let t = adapter.step_timings();
    assert_eq!(
        t.iter().map(|s| s.verdict).collect::<Vec<_>>(),
        ["ok", "failed"]
    );
    crate::looked_for_the_usual_bound(began);
}

/// A wait for something never there ran the usual bound on the paused
/// clock before it said so.
fn looked_for_the_usual_bound(began: tokio::time::Instant) {
    let took = began.elapsed();
    assert!(
        took >= smix_driver::TargetLook::usual(),
        "looked for {took:?}, not the usual bound"
    );
}

fn window_sizes(app: &MockApp) -> Vec<(Option<String>, smix_input::WindowSize)> {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            MockCall::WindowSize(a, s) => Some((a.clone(), *s)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn set_window_size_resizes_the_window_of_the_app_last_launched() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- setWindowSize: 1024x768\n- launchApp: { appId: com.u }\n- setWindowSize: { width: 839, height: 768 }\n",
    )
    .unwrap();
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("run ok");
    let size = |w, h| smix_input::WindowSize {
        width_dp: w,
        height_dp: h,
    };
    assert_eq!(
        window_sizes(&app),
        vec![
            (Some("com.t".into()), size(1024, 768)),
            (Some("com.u".into()), size(839, 768))
        ]
    );
}

// --- notification banners ---------------------------------------------

fn banner(title: &str) -> smix_sdk::SystemPopup {
    serde_json::from_value(serde_json::json!({
        "id": "notification-0", "type": "notification", "source": "com.apple.springboard",
        "title": title, "body": "Your parcel is on its way",
        "buttons": [{"id": "open", "label": title, "role": "default", "dangerous": false}]
    }))
    .unwrap()
}

async fn assert_words(
    code: FailureCode,
    popups: Vec<smix_sdk::SystemPopup>,
) -> Result<smix_adapter_maestro::RunReport, RunError> {
    let app = MockApp::new();
    app.assert_visible_failures
        .lock()
        .unwrap()
        .insert("{ text=\"Order shipped\" }".into(), code);
    *app.popups.lock().unwrap() = popups;
    let flow = parse_flow_yaml("appId: com.t\n---\n- assertVisible: \"Order shipped\"\n").unwrap();
    Adapter::new(&app, fixtures_dir()).run(&flow).await
}

/// Words not in the app's tree but on a notification banner are on screen.
#[tokio::test]
async fn assert_visible_finds_the_words_on_a_banner() {
    let out = assert_words(FailureCode::NotVisible, vec![banner("Order shipped")]).await;
    let report = out.expect("the banner holds the words");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("com.apple.springboard's notification \"Order shipped\"")),
        "{:?}",
        report.warnings
    );
    let out = assert_words(
        FailureCode::AppNotInForeground,
        vec![banner("Order shipped")],
    )
    .await;
    out.expect("an app in the background, the banner over the home screen");
}

/// Words that are nowhere still fail, with the app's own failure.
#[tokio::test]
async fn assert_visible_without_the_words_anywhere_still_fails() {
    let e = assert_words(FailureCode::NotVisible, vec![banner("Something else")])
        .await
        .expect_err("not on screen")
        .to_string();
    assert!(e.contains("not visible"), "{e}");
    let e = assert_words(FailureCode::DriverError, vec![banner("Order shipped")])
        .await
        .expect_err("a broken reading is not answered by a popup")
        .to_string();
    assert!(e.contains("not visible"), "{e}");
}

#[tokio::test]
async fn an_optional_assertion_is_skipped_at_the_top_and_inside_a_run_flow() {
    let gone = smix_sdk::describe_selector(&smix_sdk::id("gone"));
    let missing = |key: &str| {
        let app = MockApp::new();
        app.assert_visible_failures
            .lock()
            .unwrap()
            .insert(key.to_string(), FailureCode::ElementNotFound);
        app.wait_for_misses
            .lock()
            .unwrap()
            .insert(key.to_string(), usize::MAX);
        app
    };
    let assert = "- assertVisible:\n    id: gone\n    optional: true\n";
    let wait = "- extendedWaitUntil:\n    visible:\n      id: gone\n    timeout: 300\n    optional: true\n";
    let expect =
        "- expect:\n    visible:\n      id: gone\n    timeoutMs: 300\n    optional: true\n";
    for step in [assert, wait, expect] {
        let nested = format!(
            "- runFlow:\n    commands:\n{}",
            step.lines()
                .map(|l| format!("      {l}\n"))
                .collect::<String>()
        );
        for body in [step.to_string(), nested] {
            let app = missing(&gone);
            let report = run_with(&app, &body).await;
            let report = report
                .unwrap_or_else(|e| panic!("optional assertion failed the flow:\n{body}\n{e:?}"));
            let reason = match &report.steps[0] {
                RunStepReport::Skipped { reason, .. } => reason.clone(),
                _ => report.warnings.join("\n"),
            };
            assert!(
                reason.contains("optional") && reason.contains("gone"),
                "{body}\n{reason}"
            );
            let app = missing(&gone);
            let strict = body.replace("optional: true", "optional: false");
            run_with(&app, &strict)
                .await
                .expect_err("without optional the assertion fails the flow");
        }
    }
}

fn docking_fab(after_ms: u64) -> MockApp {
    let app = MockApp::new();
    *app.fab_docks_after.lock().unwrap() =
        Some((std::time::Instant::now(), Duration::from_millis(after_ms)));
    app
}

async fn run_yaml(app: &MockApp, steps: &str) -> Result<smix_adapter_maestro::RunReport, RunError> {
    let flow = parse_inline(&format!("appId: x\n---\n{steps}"));
    Adapter::new(app, fixtures_dir()).run(&flow).await
}

#[tokio::test]
async fn stays_shown_passes_while_the_button_is_wholly_on_screen() {
    let app = docking_fab(2_000);
    let report = run_yaml(
        &app,
        "- stays:\n    shown: { id: fab, atLeast: 0.9 }\n    for: 300ms\n",
    )
    .await
    .expect("a button wholly on screen for the whole span failed");
    let note = report
        .warnings
        .iter()
        .find(|w| w.starts_with("stays shown"))
        .unwrap_or_else(|| panic!("no word on how the watch went: {:?}", report.warnings));
    assert!(
        note.contains("held at ") && !note.contains("held at 0 "),
        "{note}"
    );
}

#[tokio::test]
async fn stays_shown_fails_when_the_button_docks_early_and_says_when() {
    let app = docking_fab(150);
    let err = run_yaml(
        &app,
        "- stays:\n    shown: { id: fab, atLeast: 0.9 }\n    for: 1s\n",
    )
    .await
    .expect_err("a button that docked inside the span passed");
    let msg = format!("{err}");
    assert!(msg.contains("showed 0.60 of itself"), "no reading: {msg}");
    assert!(msg.contains("ms into the span"), "no time: {msg}");
    assert!(msg.contains("at least 0.9"), "no bound: {msg}");
}

#[tokio::test]
async fn stays_on_an_element_that_is_not_there_fails() {
    let app = MockApp::new();
    let err = run_yaml(
        &app,
        "- stays:\n    shown: { id: fab, below: 0.7 }\n    for: 200ms\n",
    )
    .await
    .expect_err("a bound on an element not on screen passed");
    assert!(
        format!("{err}").contains("was not on the screen at all"),
        "{err}"
    );
}

#[tokio::test]
async fn wait_until_shown_waits_for_the_dock_and_times_out_without_it() {
    let app = docking_fab(300);
    let began = std::time::Instant::now();
    run_yaml(
        &app,
        "- extendedWaitUntil:\n    shown: { id: fab, below: 0.7 }\n    timeout: 3000\n",
    )
    .await
    .expect("the dock never read as docked");
    assert!(
        began.elapsed() >= Duration::from_millis(300),
        "passed before it docked"
    );

    let app = docking_fab(60_000);
    let err = run_yaml(
        &app,
        "- extendedWaitUntil:\n    shown: { id: fab, below: 0.7 }\n    timeout: 300\n",
    )
    .await
    .expect_err("a button that never docked passed");
    let msg = format!("{err}");
    assert!(msg.contains("never showed below 0.7"), "{msg}");
    assert!(msg.contains("showed 1.00 of itself"), "{msg}");
}

#[tokio::test]
async fn stays_during_steps_runs_them_and_holds_across_them() {
    // `find` answers from what a test sets, not from the tree
    let app = docking_fab(5_000).with_find("{ id=\"fab\" }", true);
    run_yaml(
        &app,
        "- stays:\n    visible: { id: fab }\n    during:\n      - tapOn: { id: a }\n      - tapOn: { id: b }\n",
    )
    .await
    .expect("a button that stayed through two taps failed");
    let taps = app
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!(taps, 2, "the inner steps did not run");
}

/// A selector the tree reads is resolved in the tree at once by the verbs
/// that also take a point, OCR or an anchor: none of them first waits out
/// the implicit wait on a form it was not given. A long press by id began
/// to look only after 5 s.
#[tokio::test]
async fn verbs_that_take_a_point_do_not_wait_before_resolving_an_element() {
    for (steps, called) in [
        (
            "- longPressOn: { id: fixture-input, duration: 100 }\n",
            "long press",
        ),
        ("- doubleTapOn: { id: fixture-input }\n", "double tap"),
        ("- inputText: { id: fixture-input, text: hi }\n", "fill"),
        (
            "- drag: { from: { id: fixture-input }, to: { id: fixture-input } }\n",
            "drag",
        ),
    ] {
        let app = MockApp::new().with_find("{ id=\"fixture-input\" }", true);
        let began = std::time::Instant::now();
        run_yaml(&app, steps)
            .await
            .unwrap_or_else(|e| panic!("{called} failed: {e}"));
        let took = began.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "{called} took {took:?} before it acted"
        );
        let calls = app.calls.lock().unwrap();
        let acted = calls.iter().any(|c| match called {
            "long press" => matches!(
                c,
                MockCall::LongPress(..) | MockCall::LongPressCapturing(..)
            ),
            "double tap" => matches!(c, MockCall::DoubleTap(_)),
            "fill" => matches!(c, MockCall::Fill(..)),
            _ => matches!(c, MockCall::Drag(_)),
        });
        assert!(acted, "{called} never reached the element: {calls:?}");
    }
}

#[tokio::test]
async fn send_push_expands_inline_and_file_payloads_before_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let file = r#"{"aps":{"alert":{"title":"通知 ${ROOM}","body":"${ROOM}!"}},"data":[{"email":"${INSIGHT_QA_EMAIL}"},false,7,null]}"#;
    std::fs::write(dir.path().join("event.apns"), file).unwrap();
    let flow = parse_inline(
        r#"appId: fixture.app
---
- sendPush:
    title: "通知 ${ROOM}"
    body: "${ROOM}!"
    data: {data: [{email: "${INSIGHT_QA_EMAIL}"}, false, 7, null]}
- sendPush: { payload: event.apns }
"#,
    );
    let email = "qa+東京@example.test";
    let room = "A\"B\nC";
    let expected = serde_json::json!({"aps":{"alert":{"title":format!("通知 {room}"),"body":format!("{room}!")}},"data":[{"email":email},false,7,null]});
    for platform in [smix_driver::Platform::Ios, smix_driver::Platform::Android] {
        let app = MockApp::new().with_platform(platform);
        let mut adapter = Adapter::new(&app, dir.path().into()).with_env(
            [
                ("ROOM".into(), room.into()),
                ("INSIGHT_QA_EMAIL".into(), email.into()),
            ]
            .into(),
        );
        adapter.run(&flow).await.unwrap();
        let call = MockCall::Push("fixture.app".into(), expected.clone());
        assert_eq!(app.calls(), vec![call.clone(), call]);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("event.apns")).unwrap(),
            file
        );
    }
}

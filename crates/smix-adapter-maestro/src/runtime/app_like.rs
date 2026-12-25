//! The part of the SDK's `App` a flow drives, as a trait tests can stand in for.

use super::*;
use smix_driver::absence::{Gone, Look};
use smix_sdk::lifecycle_read::{LaunchRead, Launched, StopRead};

/// What typing into a field read back, or the failure it is.
pub(crate) type Typed = Result<smix_sdk::TypedRead, ExpectationFailure>;

/// Subset of [`smix_sdk::App`] needed by [`Adapter::run`]. The blanket
/// impl below forwards 1:1 to the real `App`; mock impls in tests
/// substitute capturing recorders for unit isolation.
#[async_trait]
pub trait AppLike: Send + Sync {
    /// The platform of the device being driven — what `when.platform`
    /// is compared against. Not async: the driver was chosen when the
    /// app was built, and asking the device would answer the same thing.
    fn platform(&self) -> smix_driver::Platform;
    /// How many of the tree's units make one device-independent point —
    /// what `rememberBounds` / `assertBoundsUnchanged` divide every box by.
    /// Mirrors [`App::pixels_per_point`].
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure>;
    /// Tap an element matched by selector, looking for it for `look_for`
    /// first. Mirrors [`App::tap`].
    async fn tap(&self, selector: &Selector, look_for: Duration) -> Result<(), ExpectationFailure>;
    /// Route tap via SDK [`App::tap_xcui`] (swift `/tap-by-id` →
    /// XCUIElement-anchored coord.tap). `Step::TapOn` calls this when
    /// the selector is `Selector::Id` and the id matches the SwiftUI
    /// modal dismiss whitelist (see `is_swiftui_modal_dismiss_id`),
    /// keeping capability parity with the SDK self-path. The runner looks
    /// for the element for `look_for`, zero being one look.
    async fn tap_xcui(&self, id: &str, look_for: Duration) -> Result<(), ExpectationFailure>;
    /// Tap with an explicit [`smix_sdk::TapMode`]. Mirrors
    /// [`App::tap_with_mode`]. Used by `tapOn: { dispatch: daemonProxy }`
    /// (XCTRunnerDaemonSession synthesize for stubborn RN Pressables).
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: smix_sdk::TapMode,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;
    /// Delete keys from the target app's persisted
    /// user-defaults store. Mirrors [`App::clear_user_defaults`].
    async fn clear_user_defaults(
        &self,
        bundle_id: &str,
        keys: &[String],
    ) -> Result<(), ExpectationFailure>;
    /// Tap at normalized coordinates. Mirrors [`App::tap_at_coord`].
    async fn tap_at_coord(&self, nx: f64, ny: f64) -> Result<ScreenAtTouch, ExpectationFailure>;
    /// Apple Vision OCR find. Mirrors [`App::find_by_text_ocr`].
    /// Returns the matching text observation's bounding box (UIKit
    /// normalized) or `None`.
    async fn find_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure>;

    /// Eval JS via fixture-side WKWebView bridge.
    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure>;
    /// Type text into the matched field. Mirrors [`App::fill`].
    async fn fill(&self, selector: &Selector, text: &str, ask: &smix_sdk::TypedAsk) -> Typed;
    /// Put text in the matched field without the keyboard. Mirrors
    /// [`App::set_text`].
    async fn set_text(&self, selector: &Selector, text: &str, ask: &smix_sdk::TypedAsk) -> Typed;
    /// Type into the field that took the focus at a place, tapping it first
    /// unless `tap` says it was tapped. Mirrors [`App::fill_at`].
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Typed;
    /// [`AppLike::fill_at`] without the keyboard. Mirrors [`App::set_text_at`].
    async fn set_text_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Typed;
    /// Press a hardware / IME key. Mirrors [`App::press_key`].
    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure>;
    /// Press a key with modifiers held. Mirrors [`App::press_key_combo`].
    async fn press_key_combo(
        &self,
        combo: &smix_input::KeyCombo,
    ) -> Result<(), ExpectationFailure> {
        Err(cannot(format!(
            "pressKey {combo}: this app sends no key combinations"
        )))
    }
    /// Scroll until selector is reached. Mirrors [`App::scroll`].
    async fn scroll(
        &self,
        selector: &Selector,
        direction: SwipeDirection,
        until: &smix_driver::ScrollUntil,
    ) -> Result<(), ExpectationFailure>;
    /// Wait for selector to become visible within `timeout`. Mirrors
    /// [`App::wait_for`] but discards the matched node.
    async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure>;
    /// Wait until selector is NOT visible within `timeout`. Mirrors
    /// [`App::wait_for_not_visible`].
    async fn wait_for_not_visible(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure>;
    /// Assert selector is currently visible. Mirrors [`App::assert_visible`].
    async fn assert_visible(&self, selector: &Selector) -> Result<(), ExpectationFailure>;
    /// Boolean visibility probe. Mirrors [`App::find`].
    async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure>;
    /// One look that says whether the screen it read held the app. Mirrors
    /// [`App::look`]; the default is a [`Self::find`] whose miss is read.
    async fn look(&self, selector: &Selector) -> Result<Look, ExpectationFailure> {
        self.find(selector).await.map(Look::from_found)
    }
    /// Wait until `selector` is not on a screen that was read. Mirrors
    /// [`App::absent`]; the default waits on [`Self::look`].
    async fn absent(
        &self,
        selector: &Selector,
        bound: Duration,
    ) -> Result<Gone, ExpectationFailure> {
        smix_driver::absence::wait_with(selector, bound, || self.look(selector)).await
    }
    /// Launch the app by bundle id. Mirrors [`App::launch`].
    async fn launch(&self, bundle_id: &str) -> Result<(), ExpectationFailure>;
    /// End the app and read whether it has ended. Mirrors
    /// [`App::stop_and_read`].
    async fn stop_and_read(&self, bundle_id: &str) -> Result<StopRead, ExpectationFailure>;
    /// Atomic fresh launch with state/keychain wipe. Mirrors
    /// [`App::launch_fresh`](smix_sdk::App::launch_fresh). Returns the
    /// warnings the planner emitted (e.g. graceful fallback when
    /// `app_path` is `None` but `clear_state=true`).
    /// `launch_arguments` are the process's arguments on iOS and string
    /// extras of the intent, in pairs, on Android; `&[]` passes none.
    async fn launch_fresh(
        &self,
        bundle_id: &str,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
        launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure>;
    /// Open a URL / deep link. Mirrors [`App::open_url`].
    async fn open_url(&self, url: &str) -> Result<(), ExpectationFailure>;
    /// Open the URL on which the app wipes its own data. A backend that can
    /// reach a physical device asks for its opt-in first, as
    /// [`App::reset_app_data_at`] does; it has no default, since one that
    /// opened the URL would leave such a backend never asking.
    async fn reset_app_data_at(&self, url: &str) -> Result<(), ExpectationFailure>;
    /// Deliver the APNs payload at `apns_json_path` to `bundle_id`.
    /// Mirrors [`App::send_push`]; a backend that cannot says so.
    async fn send_push(
        &self,
        bundle_id: &str,
        apns_json_path: &str,
    ) -> Result<(), ExpectationFailure> {
        let _ = (bundle_id, apns_json_path);
        Err(cannot("sendPush is not available on this backend"))
    }
    /// Enumerate any system-level (SpringBoard / share-sheet)
    /// alert currently on screen. Mirrors [`App::system_popups`]. Used by
    /// the adapter to auto-dismiss the iOS 17+ "Open in `<App>`?" alert that
    /// follows `openLink` against a custom URL scheme.
    async fn system_popups(&self) -> Result<Vec<smix_sdk::SystemPopup>, ExpectationFailure>;
    /// Invoke a button on a popup surfaced by [`Self::system_popups`].
    /// Mirrors [`App::system_popup_action`].
    async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure>;
    /// Bring an already-installed bundle to foreground without restart, and
    /// read whether it, or `front` when given, is in front. Mirrors
    /// [`App::foreground_and_read`]. Used by `Step::LaunchApp`
    /// `stopApp=false` arm.
    async fn foreground_and_read(
        &self,
        bundle_id: &str,
        front: Option<&str>,
    ) -> Result<LaunchRead, ExpectationFailure>;
    /// Typed `launchApp` dispatch entry for the sub-parameter set, with its
    /// read back. Mirrors [`App::launch_and_read`].
    async fn launch_and_read(
        &self,
        opts: &LaunchAppOptions,
    ) -> Result<Launched, ExpectationFailure>;
    /// Swipe between two normalized coordinates. Mirrors
    /// [`App::swipe_at_coord`] escape hatch.
    async fn swipe_at_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure>;
    /// Two fingers in one gesture. Mirrors [`App::pinch`].
    async fn pinch(&self, pinch: &smix_input::Pinch) -> Result<(), ExpectationFailure>;
    /// Press, hold, move, rest, lift. Mirrors [`App::drag`]. An app that
    /// cannot hold a touch refuses by name.
    async fn drag(&self, _drag: &smix_input::Drag) -> Result<(), ExpectationFailure> {
        Err(cannot(
            "drag: this app cannot hold a touch down while it moves",
        ))
    }
    /// A mouse pointer over a point or off the app. Mirrors [`App::mouse`].
    /// An app with no pointer refuses by name.
    async fn mouse(&self, mouse: &smix_input::Mouse) -> Result<(), ExpectationFailure> {
        Err(cannot(format!(
            "mouse {}: this app has no mouse pointer",
            mouse.kind()
        )))
    }
    /// Resize the desktop window of `app_id`. Mirrors
    /// [`App::set_window_size`]. An app with no window refuses by name.
    async fn set_window_size(
        &self,
        _app_id: Option<&str>,
        size: smix_input::WindowSize,
    ) -> Result<(), ExpectationFailure> {
        Err(cannot(format!(
            "setWindowSize {size}: this app has no window to resize"
        )))
    }
    /// Where the desktop window of `app_id` sits, in px. Mirrors
    /// [`App::window_bounds`]. An app with no window refuses by name.
    async fn window_bounds(
        &self,
        _app_id: Option<&str>,
    ) -> Result<smix_input::WindowBounds, ExpectationFailure> {
        Err(cannot(
            "takeScreenshot window: this app has no window of its own",
        ))
    }
    /// Viewport scroll one swipe in the given direction. Mirrors
    /// [`App::scroll_screen`].
    async fn scroll_screen(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure>;
    /// Dismiss the on-screen keyboard. Mirrors [`App::hide_keyboard`].
    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure>;
    /// Capture a screenshot. Mirrors [`App::screenshot`].
    async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure>;
    /// Capture a frame preferring the fast raw-BGRA path. Mirrors
    /// [`App::capture_bgra`]. The default impl wraps [`screenshot`](Self::screenshot)
    /// as a PNG frame so mock backends keep working.
    async fn capture_frame(&self) -> Result<smix_sdk::CapturedFrame, ExpectationFailure> {
        self.screenshot().await.map(smix_sdk::CapturedFrame::Png)
    }
    /// Session-scoped in-place data clear. Default
    /// impl errors — the real path is only meaningful when a session
    /// is open and the driver is iOS + host has SimctlClient access.
    /// The `App` impl overrides with the full three-step
    /// orchestration.
    async fn clear_app_data(&self) -> Result<(), ExpectationFailure> {
        Err(cannot(
            "AppLike::clear_app_data not implemented on this backend",
        ))
    }
    /// Same as [`clear_app_data`](Self::clear_app_data), but applies caller-
    /// supplied launchArguments + launchEnvironment on the runner-side
    /// launch step. Default impl delegates to `clear_app_data`
    /// (ignores args) so mock backends stay working.
    async fn clear_app_data_with_launch(
        &self,
        _launch_args: &[String],
        _launch_env: &std::collections::BTreeMap<String, String>,
    ) -> Result<(), ExpectationFailure> {
        self.clear_app_data().await
    }
    /// Snapshot the runner's a11y tree. Mirrors
    /// [`App::tree`]. Used by `write_step_debug` to persist
    /// `step-<N>-fail.tree.json` alongside the fail PNG. Default impl
    /// returns an `ExpectationFailure` so mocks that don't need this
    /// call keep compiling without changes.
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        Err(cannot("AppLike::tree not implemented on this backend"))
    }
    /// The tree a gesture's place is read from: on iOS, the SDK's asks a
    /// read lost in transport again, as a find does.
    async fn place_tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        self.tree().await
    }
    /// Write a literal to device pasteboard.
    /// Mirrors [`App::set_clipboard`].
    async fn set_clipboard(&self, text: &str) -> Result<(), ExpectationFailure>;
    /// Read the device pasteboard. Mirrors [`App::get_clipboard`].
    /// Used by `runFlow.as: <name>` to capture the subflow's pasteboard
    /// state (canonical "what the subflow's `copyTextFrom` left behind")
    /// into the parent flow's outputs map.
    async fn get_clipboard(&self) -> Result<String, ExpectationFailure>;
    /// Paste into focused field. `None` reads clipboard first.
    /// Mirrors [`App::paste_text`].
    async fn paste_text(&self, text: Option<&str>, ask: &smix_sdk::TypedAsk) -> Typed;
    /// Copy matched element's text content to device pasteboard.
    /// Mirrors [`App::copy_text_from`].
    async fn copy_text_from(&self, selector: &Selector) -> Result<(), ExpectationFailure>;
    /// Double-tap an element, looking for it for `look_for` first. Mirrors
    /// [`App::double_tap`].
    async fn double_tap(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;
    /// Double-tap a place. Mirrors [`App::double_tap_at_coord`].
    ///
    /// Defaulted so an implementor outside this workspace keeps
    /// compiling — the trait is public and adding a required method to
    /// one is a major version. The default refuses rather than doing
    /// nothing: a gesture that silently does not happen is the failure
    /// mode this whole line of work is about. Everything in this tree
    /// overrides it.
    async fn double_tap_at_coord(
        &self,
        _nx: f64,
        _ny: f64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        Err(no_place_gesture("double_tap_at_coord", "double-tap"))
    }
    /// Long-press a place. Mirrors [`App::long_press_at_coord`].
    /// Defaulted for the same reason as [`AppLike::double_tap_at_coord`].
    async fn long_press_at_coord(
        &self,
        _nx: f64,
        _ny: f64,
        _duration_ms: u64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        Err(no_place_gesture("long_press_at_coord", "long press"))
    }
    /// Tap one element several times, spaced on the event timeline.
    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;

    /// Navigation back — iOS navbar back / edge swipe, Android
    /// KEYCODE_BACK. Distinct from any keyboard key.
    async fn go_back(&self) -> Result<(), ExpectationFailure>;
    /// Long-press for `duration`. Mirrors [`App::long_press`].
    async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;
    /// Long-press while capturing the held state. Mirrors
    /// [`App::long_press_capturing`].
    async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure>;
    /// Set sim location. Mirrors [`App::set_location`].
    async fn set_location(&self, latitude: f64, longitude: f64) -> Result<(), ExpectationFailure>;
    /// Stop simulating one. Mirrors [`App::clear_location`].
    async fn clear_location(&self) -> Result<(), ExpectationFailure>;
    /// Interpolate sim location. Mirrors [`App::travel`].
    async fn travel(
        &self,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), ExpectationFailure>;
    /// Batch permission setter. Mirrors [`App::set_permissions`].
    async fn set_permissions(
        &self,
        bundle_id: &str,
        permissions: &[(Permission, PermissionAction)],
    ) -> Result<(), ExpectationFailure>;
    /// Add media to sim library. Mirrors [`App::add_media`].
    async fn add_media(&self, paths: &[String]) -> Result<(), ExpectationFailure>;
    /// Rotate sim via swift XCUIDevice. Mirrors [`App::set_orientation`].
    async fn set_orientation(
        &self,
        orientation: smix_sdk::MaestroOrientation,
    ) -> Result<(), ExpectationFailure>;
    /// Fold or unfold a foldable simulator. Mirrors [`App::set_posture`].
    ///
    /// The default refuses: a test double that does not model a hinge
    /// says so rather than passing a fold it never made.
    ///
    /// Since smix 20.1.0.
    async fn set_posture(&self, posture: smix_sdk::Posture) -> Result<(), ExpectationFailure> {
        let posture = posture.name();
        Err(cannot(format!(
            "setPosture {posture}: this app driver cannot fold a device"
        )))
    }
    /// Turn the Digital Crown. Mirrors [`App::rotate_crown`]; refused by
    /// default for the same reason as [`Self::set_posture`].
    async fn rotate_crown(
        &self,
        rotations: f64,
        _velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        Err(cannot(format!(
            "rotateCrown {rotations}: this app driver cannot turn a crown"
        )))
    }
    /// Start sim display recording. Mirrors [`App::start_recording`].
    async fn start_recording(&self, path: &str) -> Result<(), ExpectationFailure>;
    /// Stop active recording. Mirrors [`App::stop_recording`].
    async fn stop_recording(&self) -> Result<(), ExpectationFailure>;
    /// Visual regression assertion. Mirrors [`App::assert_screenshot`]. Outcome
    /// distinguishes auto-record (first run) from diff-matched (steady state).
    async fn assert_screenshot(
        &self,
        check: &smix_sdk::ScreenshotCheck<'_>,
    ) -> Result<smix_sdk::AssertScreenshotOutcome, ExpectationFailure>;
}

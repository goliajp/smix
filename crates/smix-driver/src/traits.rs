//! `Driver` trait: cross-platform sense + act abstraction.
//!
//! A `Driver` senses and acts through the iOS or Android runner.
//! The SDK's `DeviceControl` handles the simulator or host through simctl
//! or adb. The SDK combines these capabilities at the app layer.

use async_trait::async_trait;
use std::time::Duration;

use smix_input::{Drag, KeyCombo, KeyName, Mouse, Pinch, SwipeDirection, WindowBounds, WindowSize};
use smix_runner_client::{IncludeScope, OcrFrame, SystemPopup, TapMode};
use smix_screen::A11yNode;
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::Orientation;

mod crown_turn;
mod not_visible;
mod platform;
mod unsupported;
pub use crown_turn::crown_turn_check;
pub use platform::Platform;

/// Sense + act capabilities for a single device. Two-trait architecture
/// pair with `smix_sdk::DeviceControl` (sim/host control in smix-sdk).
///
/// Signatures intentionally match iOS impl (`IosDriver` inherent methods)
/// 1:1 so the trait impl is a pure delegation layer.
#[async_trait]
pub trait Driver: Send + Sync {
    /// Platform identifier — `Platform::Ios` or `Platform::Android`.
    fn platform(&self) -> Platform;

    /// iOS-only escape hatch: access `IosDriver`'s inherent
    /// `runner()` for capsule recording (start_record / stop_record) +
    /// `describe()` aggregation. Android impl returns `None`. Default
    /// `None` so non-iOS impls don't need to implement.
    fn as_ios_driver(&self) -> Option<&crate::IosDriver> {
        None
    }

    /// The runner this driver talks to, when it has one.
    ///
    /// Distinct from [`Driver::as_ios_driver`] on purpose. That one asks
    /// "is this the iOS driver", and `smix_sdk::App` uses its `Some` as
    /// the iOS session precondition — widening it to Android would start
    /// demanding a session id from a platform that has none. This asks a
    /// different question: who can take a picture of the screen from
    /// inside the process that just acted. Both drivers can answer it,
    /// and for as long as only one was asked, `tap --then-screenshot`
    /// had two implementations and Android met the one that 501s.
    fn runner_client(&self) -> Option<&smix_runner_client::HttpRunnerClient> {
        None
    }

    /// Set the target bundle id sent to the runner as the
    /// `App-Bundle-Id` header on every request. iOS rebinds
    /// `XCUIApplication(bundleIdentifier:)` per request with it;
    /// Android spells `<pkg>:id/<tag>` resource ids with it. Both
    /// override; the default no-op is for impls that talk to neither.
    fn set_target_bundle_id(&mut self, _bundle: &str) {}

    /// Enable `App-Activate: true` header on every request so the iOS
    /// runner calls `.activate()` on the resolved target before
    /// operating.
    ///
    /// iOS-only by design, not by omission: Android foregrounds with an
    /// `am start` shell command, which is a once-per-session action
    /// rather than something to repeat on every request.
    fn set_auto_activate(&mut self, _activate: bool) {}

    /// Send text input as key events (`Input-Dispatch-Mode: key-events`).
    /// The same field is looked for and tapped. On iOS the keys are then sent
    /// even when the focus was not seen in it, to whatever holds it, and the
    /// reading is unread. Default no-op.
    fn set_force_key_events(&mut self, _force: bool) {}

    /// How a tap, double tap or long press waits for its target to stop
    /// moving before touching it. Default no-op: a driver that does not
    /// wait has nothing to configure.
    fn set_settle(&mut self, _settle: crate::settle::Settle) {}

    /// End a wait for an element early once the screen has not changed
    /// for `limit` and the element is still not on it; `None` waits the
    /// whole timeout. Default no-op. See [`crate::poll::Stillness`].
    fn set_give_up_when_still(&mut self, _limit: Option<Duration>) {}

    /// Attach a `Session-Id` header to every subsequent
    /// request. Set to `Some(id)` after `POST /session/open`; set to
    /// `None` to revert to the legacy per-request rebind path (which
    /// is rate-limited to at most one `.activate()` per 5 s per
    /// bundle-id). Default no-op — only impls backed by
    /// an HTTP runner override.
    fn set_session_id(&mut self, _id: Option<String>) {}

    // === Sense (9) ============================================================

    /// Fetch full a11y tree (`GET /tree`).
    async fn tree(&self, include: Option<IncludeScope>) -> Result<A11yNode, ExpectationFailure>;

    /// Boolean existence quick-probe.
    async fn find(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, ExpectationFailure>;

    /// Resolve selector → single matching node.
    async fn find_one(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Option<A11yNode>, ExpectationFailure>;

    /// Resolve selector → all matching nodes.
    async fn find_all(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Vec<A11yNode>, ExpectationFailure>;

    /// Resolve selector → centroid as viewport-normalized `(nx, ny)`.
    async fn find_norm_coord(
        &self,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure>;

    /// Apple Vision / ML Kit OCR find text in current screenshot.
    /// `recognition_level` is `"accurate"` or `"fast"`.
    async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, ExpectationFailure>;

    /// List visible system-level popups (alerts, permission dialogs).
    async fn system_popups(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<Vec<SystemPopup>, ExpectationFailure>;

    /// Tap a button on a system popup by id.
    async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure>;

    /// Wait until selector resolves (returns matched node when ready).
    async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure>;

    /// Wait until the selector resolves to nothing.
    ///
    /// A default method rather than a required one: it is the same poll
    /// over `find` on either platform, and this capability already
    /// existed twice — once in the SDK's `App::wait_for_not_visible` and
    /// nowhere else, so the CLI had presence and not absence. A third
    /// copy in `act.rs` was the alternative.
    ///
    /// `find` and not `find_one`: the on-screen sense of visible is what
    /// `wait_for`'s mirror has to use, or "gone" would mean "scrolled
    /// out of view but still in the tree" on one side and not the other.
    async fn wait_for_not_visible(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure> {
        not_visible::wait(self, selector, timeout).await
    }

    // === Act (17) ============================================================

    /// Tap a selector `times` times, spaced on the event timeline.
    ///
    /// Default is one resolve per touch through [`Self::tap_for`], which is
    /// what every platform can already do. A runner that can take the
    /// touches in one request overrides this and gets an interval the
    /// caller states rather than one the round trip decides.
    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        _interval_ms: Option<u32>,
        _hold_ms: Option<u32>,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        for _ in 0..times.max(1) {
            self.tap_for(selector, include, look_for).await?;
        }
        Ok(())
    }

    /// Tap a selector, and report what the touch landed on.
    ///
    /// A platform that cannot answer says so with
    /// `ActOutcome::unjudged()` rather than with a bare success. "I
    /// could not tell" is a different fact from "it landed", and only
    /// one of them is what a caller reads out of a tap that returned
    /// without error.
    async fn tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        self.tap_for(selector, include, crate::TargetLook::usual())
            .await
    }

    /// [`Self::tap`], looking for the target for `look_for` instead of
    /// the table's default; zero is one look.
    async fn tap_for(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::ActOutcome, ExpectationFailure>;

    /// Tap with explicit mode (Path A vs Path B), looked for for `look_for`.
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: TapMode,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;

    /// Tap at viewport-normalized coordinate (escape hatch), once the
    /// screen has stopped moving; the answer says what it was doing.
    async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure>;

    /// Double-tap at a viewport-normalized coordinate. Defaulted so an implementor outside
    /// this workspace keeps compiling, and to a refusal: a gesture that silently does not
    /// happen is the failure this guards against. Both drivers here override it.
    async fn double_tap_at_norm_coord(
        &self,
        _nx: f64,
        _ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        Err(unsupported::double_tap())
    }

    /// Long-press at a viewport-normalized coordinate. Defaulted for
    /// the same reason as [`Driver::double_tap_at_norm_coord`].
    async fn long_press_at_norm_coord(
        &self,
        _nx: f64,
        _ny: f64,
        _duration_ms: u64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        Err(unsupported::long_press())
    }

    /// Tap by accessibility identifier via the swift `/tap-by-id`
    /// route (IOHID synthesize at element-frame center).
    async fn tap_by_id(&self, id: &str) -> Result<(), ExpectationFailure>;

    /// Double-tap a selector, looked for for `look_for`; zero is one look.
    async fn double_tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure>;

    /// Long-press a selector for `duration`.
    ///
    /// Returns when the touch was held, on this host's clock, so a
    /// caller capturing frames alongside can tell whether they fall
    /// inside the press. A platform whose runner cannot report the
    /// bounds returns [`PressTiming::unplaceable`](crate::PressTiming::unplaceable) — which reads as "I
    /// cannot tell", not as a press that happened at time zero.
    async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<crate::PressTiming, ExpectationFailure> {
        self.long_press_for(selector, duration, include, crate::TargetLook::usual())
            .await
    }

    /// [`Self::long_press`], looking for the target for `look_for`
    /// instead of the table's default; zero is one look.
    async fn long_press_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::PressTiming, ExpectationFailure>;

    /// Fill text into a focused / matched input: [`Self::fill_for`] with
    /// the table's default.
    async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        let look = crate::TargetLook::usual();
        self.fill_for(selector, text, ask, include, clear_first, look)
            .await
    }

    /// Fill text into a matched input, looked for for `look_for` (zero is
    /// one look), or into the focused one, which is not looked for. A
    /// field that was not found fails before anything types or clears.
    ///
    /// `clear_first` empties the field before typing, as "fill" means;
    /// false appends, as maestro's `inputText` does, so a ported flow that
    /// types twice into one field continues the first.
    ///
    /// The result is what the field read back after the keys; a field
    /// that reads other text fails with that reading.
    async fn fill_for(
        &self,
        selector: &Selector,
        text: &str,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<crate::TypedRead, ExpectationFailure>;

    /// Put `text` in the field at `point`, a share (0 to 1) of the screen's width and height.
    ///
    /// The place is tapped to give the field the focus, unless `tap` is [`crate::PlaceTap::Made`].
    /// `entry` is the keyboard, or the text set whole, which iOS refuses before it taps.
    /// `clear_first` empties the field before the text goes in; false adds to what it holds.
    ///
    /// Nothing is typed or cleared when the focused field's box does not hold the point, or no
    /// field took the focus, and that fails. With `ask.key_events` iOS types all the same, into
    /// whatever holds the focus, and the reading is unread. On Android the field is judged for
    /// the clear and again for the text, so a refusal of the second leaves it emptied; with
    /// `clear_first`, a text too long to send is refused there before the tap.
    ///
    /// The result is what the field read back, matched only when the runner judged the focus to
    /// be at the place; other text fails with that reading. On iOS an empty `text` without
    /// `clear_first` sends nothing after the tap and is unread.
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &crate::TypedAsk,
        clear_first: bool,
        entry: crate::Entry,
        tap: crate::PlaceTap,
    ) -> Result<crate::TypedRead, ExpectationFailure>;

    /// Put `text` in a focused / matched input without the keyboard:
    /// the field is given its new content as a whole, so an input method
    /// that composes keys into another script cannot change it. The field
    /// is read back as a typed one is. A platform with no such way
    /// refuses by name; nothing falls back to typing.
    async fn set_text(
        &self,
        selector: &Selector,
        text: &str,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<crate::TypedRead, ExpectationFailure>;

    /// Clear the focused input, or a matched one looked for for `look_for`:
    /// what the field held before, and whether it was read empty after.
    async fn clear(
        &self,
        selector: &Selector,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::Cleared, ExpectationFailure>;

    /// Press a named key (Return / Tab / Backspace / etc).
    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure>;

    /// Whether any of these tree-matched nodes is on screen right now.
    ///
    /// Asked by [`crate::scroll_until`] before it trusts a tree match's
    /// frame. A platform whose tree can hold a stale frame answers from
    /// a live query; one whose tree is read live answers `true`.
    ///
    /// Failing to ask is an error, not an answer.
    async fn confirm_on_screen(&self, matched: &[&A11yNode]) -> Result<bool, ExpectationFailure>;

    /// How many of this platform's tree units make one device-independent
    /// point: boxes are divided by it so a tolerance means the same everywhere.
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure>;

    /// One step of a scroll: `direction` is where to look, the finger goes the other way.
    async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure>;

    /// One step of a bare scroll, on its own route: no swipe is sent.
    async fn scroll_screen(&self, s: &smix_input::ScreenScroll) -> Result<(), ExpectationFailure>;

    /// Swipe between two viewport-normalized coords.
    async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure>;

    /// Two fingers moved apart or together about a point, with an optional
    /// drag before they lift. A finger that would leave the screen is the
    /// runner's refusal, not a clipped gesture.
    async fn pinch(&self, pinch: &Pinch) -> Result<(), ExpectationFailure>;

    /// One finger pressed and held, moved, rested and lifted, in one touch.
    /// Refused by default, as [`Driver::double_tap_at_norm_coord`] is.
    async fn drag(&self, _drag: &Drag) -> Result<(), ExpectationFailure> {
        Err(unsupported::drag())
    }

    /// A mouse pointer resting over a point or leaving the app: events a
    /// desktop window's hover styles and menus answer and a touch does not.
    /// A platform with no pointer refuses by name, turning nothing into a touch.
    async fn mouse(&self, mouse: &Mouse) -> Result<(), ExpectationFailure> {
        Err(unsupported::mouse(mouse))
    }

    /// Resize the desktop window of `app` (the app in front when `None`)
    /// and read back the size it then has, which the caller compares with
    /// what it asked for. A platform whose apps have no window to resize
    /// refuses by name.
    async fn set_window_size(
        &self,
        _app: Option<&str>,
        size: WindowSize,
    ) -> Result<WindowSize, ExpectationFailure> {
        Err(unsupported::window_size(size))
    }

    /// Where the desktop window of `app` (the app in front when `None`)
    /// sits on its display, in px, its caption bar included. A platform
    /// whose apps have no window of their own refuses by name.
    async fn window_bounds(&self, _app: Option<&str>) -> Result<WindowBounds, ExpectationFailure> {
        Err(unsupported::window_bounds())
    }

    /// Press a key with modifiers held — a keyboard shortcut. A platform
    /// that cannot send one refuses by name.
    async fn press_key_combo(&self, combo: &KeyCombo) -> Result<(), ExpectationFailure> {
        Err(unsupported::key_combo(combo))
    }

    /// Dismiss the keyboard.
    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure>;

    /// `hide_keyboard`, and how the keyboard was put away when the device says.
    async fn hide_keyboard_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        self.hide_keyboard().await.map(|()| None)
    }

    /// Trigger "back" gesture (iOS edge-swipe / Android KEYCODE_BACK).
    async fn back(&self) -> Result<(), ExpectationFailure> {
        self.back_saying().await.map(drop)
    }

    /// [`Driver::back`], and the runner's reading that settled it (`settledBy`), if it says.
    async fn back_saying(&self) -> Result<Option<String>, ExpectationFailure>;

    /// Rotate the device.
    async fn set_orientation(&self, orientation: Orientation) -> Result<(), ExpectationFailure>;

    /// Turn the Digital Crown `rotations` turns (one is a full turn), at `velocity` turns a
    /// second when given; a positive turn scrolls a list on towards its later rows. Callers
    /// check the turn with [`crate::crown_turn_check`] first. Only an Apple Watch and an
    /// Apple Vision Pro have a crown, so this defaults to a refusal, which Android keeps.
    async fn rotate_crown(
        &self,
        _rotations: f64,
        _velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        Err(unsupported::no_crown())
    }

    /// Bring app to foreground.
    async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure>;

    /// Evaluate JavaScript in a WebView (iOS: fixture bridge :28080;
    /// Android: Chrome DevTools Protocol via adb forward).
    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure>;
}

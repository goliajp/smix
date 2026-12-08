//! iOS `Driver` impl. Pure delegation layer onto the existing
//! `IosDriver` (renamed from `SimctlDriver`) inherent methods in lib.rs,
//! except `set_text`, which iOS refuses.

use async_trait::async_trait;
use std::time::Duration;

use smix_error::FailureCode;
use smix_input::{Drag, KeyCombo, KeyName, Mouse, Pinch, SwipeDirection, WindowBounds, WindowSize};
use smix_runner_client::{IncludeScope, OcrFrame, RunnerTransportError, SystemPopup, TapMode};
use smix_screen::A11yNode;
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::traits::{Driver, Platform};
use crate::{IosDriver, Orientation};

#[async_trait]
impl Driver for IosDriver {
    fn platform(&self) -> Platform {
        Platform::Ios
    }

    fn as_ios_driver(&self) -> Option<&IosDriver> {
        Some(self)
    }

    fn runner_client(&self) -> Option<&smix_runner_client::HttpRunnerClient> {
        Some(self.runner())
    }

    /// iOS impl: mutate the wrapped `HttpRunnerClient` so every
    /// subsequent request carries the `App-Bundle-Id` header. Runner
    /// side rebinds `XCUIApplication(bundleIdentifier:)` per request.
    fn set_target_bundle_id(&mut self, bundle: &str) {
        self.runner_mut().set_target_bundle_id(bundle);
    }

    /// iOS impl: mutate the wrapped client to send
    /// `App-Activate: true` on every request.
    fn set_auto_activate(&mut self, activate: bool) {
        self.runner_mut().set_auto_activate(activate);
    }

    /// iOS impl: force key-event dispatch mode on the
    /// wrapped client. Sends `Input-Dispatch-Mode: key-events` header
    /// on every request; runner-side dispatches via daemon key events
    /// instead of a11y-anchored XCUIElement.typeText.
    fn set_settle(&mut self, settle: crate::settle::Settle) {
        self.settle = settle;
    }

    fn set_give_up_when_still(&mut self, limit: Option<Duration>) {
        self.give_up_when_still = limit;
    }

    fn set_force_key_events(&mut self, force: bool) {
        use smix_runner_client::InputDispatchMode;
        if force {
            self.runner_mut()
                .set_input_dispatch_mode(InputDispatchMode::KeyEvents);
        }
    }

    /// iOS impl: attach / clear the `Session-Id` header on
    /// every subsequent request. When set, the runner short-circuits
    /// per-request activation and reuses the session-cached
    /// XCUIApplication binding.
    fn set_session_id(&mut self, id: Option<String>) {
        match id {
            Some(sid) => self.runner_mut().set_session_id(sid),
            None => self.runner_mut().clear_session_id(),
        }
    }

    // === Sense ===

    async fn tree(&self, include: Option<IncludeScope>) -> Result<A11yNode, ExpectationFailure> {
        IosDriver::tree(self, include).await
    }

    async fn find(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, ExpectationFailure> {
        IosDriver::find(self, selector, include).await
    }

    async fn find_one(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Option<A11yNode>, ExpectationFailure> {
        IosDriver::find_one(self, selector, include).await
    }

    async fn find_all(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Vec<A11yNode>, ExpectationFailure> {
        IosDriver::find_all(self, selector, include).await
    }

    async fn find_norm_coord(
        &self,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure> {
        IosDriver::find_norm_coord(self, selector).await
    }

    async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        IosDriver::find_text_by_ocr(self, text, locales, recognition_level).await
    }

    async fn system_popups(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<Vec<SystemPopup>, ExpectationFailure> {
        IosDriver::system_popups(self, include).await
    }

    async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        IosDriver::system_popup_action(self, popup_id, button_id).await
    }

    async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        IosDriver::wait_for(self, selector, timeout, include).await
    }

    // === Act ===

    async fn tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        IosDriver::tap(self, selector, include).await
    }

    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::tap_burst(self, selector, times, interval_ms, hold_ms, include).await
    }

    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: TapMode,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::tap_with_mode(self, selector, mode, include).await
    }

    async fn double_tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        IosDriver::double_tap_at_norm_coord(self, nx, ny).await
    }

    async fn long_press_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        IosDriver::long_press_at_norm_coord(self, nx, ny, duration_ms).await
    }

    async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        IosDriver::tap_at_norm_coord(self, nx, ny).await
    }

    async fn tap_by_id(&self, id: &str) -> Result<(), ExpectationFailure> {
        IosDriver::tap_by_id(self, id).await
    }

    async fn double_tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::double_tap(self, selector, include).await
    }

    async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<crate::PressTiming, ExpectationFailure> {
        IosDriver::long_press(self, selector, duration, include).await
    }

    async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::fill(self, selector, text, include, clear_first).await
    }

    async fn set_text(
        &self,
        _selector: &Selector,
        _text: &str,
        _include: Option<IncludeScope>,
        _clear_first: bool,
    ) -> Result<(), ExpectationFailure> {
        // XCUITest gives a field its text only by typing it; the one way
        // around the keyboard on a simulator is the pasteboard, which is
        // shared with the user's Mac and their other devices.
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "IosDriver::set_text: setting a field's text without the keyboard is \
                      Android-only; XCUITest enters text by typing it. Use inputText without \
                      `method: setText` on iOS."
                .into(),
            ..Default::default()
        }))
    }

    async fn clear(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::clear(self, selector, include).await
    }

    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        IosDriver::press_key(self, key).await
    }

    async fn confirm_on_screen(&self, matched: &[&A11yNode]) -> Result<bool, ExpectationFailure> {
        IosDriver::confirm_on_screen(self, matched, None).await
    }

    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(1.0) // XCUITest reports every frame in points already
    }

    async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        IosDriver::swipe_once(self, direction).await
    }

    async fn scroll_screen(&self, s: &smix_input::ScreenScroll) -> Result<(), ExpectationFailure> {
        let sent = self.runner().scroll_screen(s).await;
        sent.map_err(crate::transport_to_failure)
    }

    async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        IosDriver::swipe_at_norm_coord(self, from, to).await
    }

    async fn pinch(&self, pinch: &Pinch) -> Result<(), ExpectationFailure> {
        IosDriver::pinch(self, pinch).await
    }

    async fn drag(&self, drag: &Drag) -> Result<(), ExpectationFailure> {
        let sent = self.runner().drag_at_norm_coord(drag).await;
        sent.map_err(crate::transport_to_failure)
    }

    async fn mouse(&self, mouse: &Mouse) -> Result<(), ExpectationFailure> {
        // XCUITest's hover is macOS-only, and a simulator's pointer is the
        // Mac's own: moving it takes it from the person at the Mac.
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "IosDriver::mouse: `{}` moves a mouse pointer, which is Android-only; \
                 XCUITest on iOS has no pointer to hover with.",
                mouse.kind()
            ),
            ..Default::default()
        }))
    }

    async fn set_window_size(
        &self,
        _app: Option<&str>,
        size: WindowSize,
    ) -> Result<WindowSize, ExpectationFailure> {
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "IosDriver::set_window_size: resizing an app's window to {size} is Android-only \
                 (a desktop window); XCUITest on iOS has no call that sizes an app's window."
            ),
            ..Default::default()
        }))
    }

    async fn window_bounds(&self, _app: Option<&str>) -> Result<WindowBounds, ExpectationFailure> {
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message:
                "IosDriver::window_bounds: a screenshot of an app's own window is Android-only \
                      (a desktop window); an iOS app fills the screen and has no window of its own."
                    .into(),
            ..Default::default()
        }))
    }

    async fn press_key_combo(&self, combo: &KeyCombo) -> Result<(), ExpectationFailure> {
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "IosDriver::press_key_combo: pressing {combo} is Android-only for now; \
                 smix's iOS runner sends single named keys, not keys with modifiers held."
            ),
            ..Default::default()
        }))
    }

    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        IosDriver::hide_keyboard(self).await.map(|_| ())
    }

    async fn hide_keyboard_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        IosDriver::hide_keyboard(self).await
    }

    async fn back(&self) -> Result<(), ExpectationFailure> {
        IosDriver::back(self).await
    }

    async fn set_orientation(&self, orientation: Orientation) -> Result<(), ExpectationFailure> {
        IosDriver::set_orientation(self, orientation).await
    }

    async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        // the device says what it is when it has no crown; that sentence is
        // the whole answer
        self.runner
            .rotate_crown(rotations, velocity)
            .await
            .map_err(|e| match e {
                RunnerTransportError::RefusedNaming { kind, saw, .. }
                    if kind == "unsupported_on_platform" =>
                {
                    ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!("rotateCrown: {saw}"),
                        ..Default::default()
                    })
                }
                e => crate::transport_to_failure(e),
            })
    }

    async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        IosDriver::foreground(self, bundle_id).await
    }

    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        IosDriver::webview_eval(self, js).await
    }
}

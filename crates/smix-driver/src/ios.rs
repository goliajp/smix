//! iOS `Driver` impl: delegation onto `IosDriver`'s inherent methods.

use async_trait::async_trait;
use std::time::Duration;

use smix_input::platform_refusal::{
    ANOTHER_DEVICE_SIZE, DRAG_ROUTE, NO_POINTER, NO_WINDOW_OF_ITS_OWN, NO_WINDOW_TO_SIZE,
    THE_WHOLE_SCREEN, TOUCH_INSTEAD, TV_DRAG_REFUSED, TYPE_INSTEAD, TYPED_ONLY,
};
use smix_input::tv_swipe::ARROWS_MOVE_THE_FOCUS;
use smix_input::{Drag, KeyCombo, KeyName, Mouse, Pinch, SwipeDirection, WindowBounds, WindowSize};
use smix_runner_client::{IncludeScope, InputDispatchMode, OcrFrame, SystemPopup, TapMode};
use smix_screen::A11yNode;
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::traits::{Driver, Platform};
use crate::{IosDriver, Orientation, key_route::KeyAsked, platform_refusal};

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

    fn set_settle(&mut self, settle: crate::settle::Settle) {
        self.settle = settle;
    }

    fn set_give_up_when_still(&mut self, limit: Option<Duration>) {
        self.give_up_when_still = limit;
    }

    /// Sends `Input-Dispatch-Mode: key-events` on every request: the
    /// runner's `/fill`, `/clear` and `/input-text` then look for the focus
    /// in the target once and send the keys even when it is not there,
    /// and the reading is unread.
    fn set_force_key_events(&mut self, force: bool) {
        if force {
            self.runner_mut()
                .set_input_dispatch_mode(InputDispatchMode::KeyEvents);
        } else {
            self.runner_mut().clear_input_dispatch_mode();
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

    async fn tap_for(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        IosDriver::tap_for(self, selector, include, look_for).await
    }

    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::tap_burst(
            self,
            selector,
            times,
            interval_ms,
            hold_ms,
            include,
            look_for,
        )
        .await
    }

    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: TapMode,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::tap_with_mode(self, selector, mode, include, look_for).await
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

    async fn tap_by_id(&self, id: &str, look_for: Duration) -> Result<(), ExpectationFailure> {
        IosDriver::tap_by_id(self, id, look_for).await
    }

    async fn double_tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::double_tap(self, selector, include, look_for).await
    }

    async fn long_press_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::PressTiming, ExpectationFailure> {
        IosDriver::long_press_for(self, selector, duration, include, look_for).await
    }

    async fn fill_for(
        &self,
        selector: &Selector,
        text: &str,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        IosDriver::fill_for(self, selector, text, ask, include, clear_first, look_for).await
    }

    /// [`crate::Driver::fill_at`], as [`IosDriver::fill_at`] makes it.
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &crate::TypedAsk,
        clear_first: bool,
        entry: crate::Entry,
        tap: crate::PlaceTap,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        IosDriver::fill_at(self, point, text, ask, clear_first, entry, tap).await
    }

    async fn set_text(
        &self,
        _selector: &Selector,
        _text: &str,
        _ask: &crate::TypedAsk,
        _include: Option<IncludeScope>,
        _clear_first: bool,
        _look_for: Duration,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        Err(platform_refusal::refused(TYPED_ONLY, TYPE_INSTEAD))
    }

    async fn clear(
        &self,
        selector: &Selector,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::Cleared, ExpectationFailure> {
        IosDriver::clear(self, selector, ask, include, look_for).await
    }

    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        IosDriver::press_key(self, key).await
    }

    async fn confirm_on_screen(&self, matched: &[&A11yNode]) -> Result<bool, ExpectationFailure> {
        Ok(IosDriver::confirm_on_screen(self, matched, None).await?)
    }

    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(1.0) // XCUITest reports every frame in points already
    }

    async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        IosDriver::swipe_once(self, direction).await
    }

    async fn scroll_screen(&self, s: &smix_input::ScreenScroll) -> Result<(), ExpectationFailure> {
        let sent = self.runner().scroll_screen(s).await;
        self.told(sent).await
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
        let Err(e) = self.runner().drag_at_norm_coord(drag).await else {
            return Ok(());
        };
        let failed = |e| {
            platform_refusal::told(
                e,
                DRAG_ROUTE,
                (TV_DRAG_REFUSED, ARROWS_MOVE_THE_FOCUS),
                crate::transport_to_failure,
            )
        };
        Err(self.failed_as(e, failed).await)
    }

    async fn mouse(&self, _mouse: &Mouse) -> Result<(), ExpectationFailure> {
        Err(platform_refusal::refused(NO_POINTER, TOUCH_INSTEAD))
    }

    async fn set_window_size(
        &self,
        _app: Option<&str>,
        _size: WindowSize,
    ) -> Result<WindowSize, ExpectationFailure> {
        Err(platform_refusal::refused(
            NO_WINDOW_TO_SIZE,
            ANOTHER_DEVICE_SIZE,
        ))
    }

    async fn window_bounds(&self, _app: Option<&str>) -> Result<WindowBounds, ExpectationFailure> {
        Err(platform_refusal::refused(
            NO_WINDOW_OF_ITS_OWN,
            THE_WHOLE_SCREEN,
        ))
    }

    async fn press_key_combo(&self, combo: &KeyCombo) -> Result<(), ExpectationFailure> {
        self.press_routed(&KeyAsked::Combo(*combo)).await
    }

    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        IosDriver::hide_keyboard(self).await.map(|_| ())
    }

    async fn hide_keyboard_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        IosDriver::hide_keyboard(self).await
    }

    async fn back_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        IosDriver::back_saying(self).await
    }

    async fn set_orientation(
        &self,
        orientation: Orientation,
    ) -> Result<crate::turn_read::TurnRead, ExpectationFailure> {
        let answer = self.turn(orientation).await?;
        Ok(crate::turn_read::of_ios_runner(orientation, answer))
    }

    async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        IosDriver::rotate_crown(self, rotations, velocity).await
    }

    async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        IosDriver::foreground(self, bundle_id).await
    }

    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        IosDriver::webview_eval(self, js).await
    }
}

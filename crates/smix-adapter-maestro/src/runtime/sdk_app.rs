//! `AppLike` for the SDK's `App`: every method forwards.

use super::*;

type Done = Result<(), ExpectationFailure>;

#[async_trait]
impl AppLike for App {
    fn platform(&self) -> smix_driver::Platform {
        self.driver().platform()
    }
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        App::pixels_per_point(self).await
    }
    async fn tap(&self, selector: &Selector, look_for: Duration) -> Done {
        // The outcome stops at the AppLike boundary for now. Carrying
        // it into RunStepReport is what puts "what the tap landed on"
        // into run-summary.json, and that is its own step rather than a
        // field threaded through on the way past.
        App::tap(self, selector, look_for).await.map(|_| ())
    }
    async fn tap_xcui(&self, id: &str, look_for: Duration) -> Done {
        App::tap_xcui(self, id, look_for).await
    }
    async fn find_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure> {
        App::find_by_text_ocr(self, text, locales).await
    }
    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        App::webview_eval(self, js).await
    }
    async fn tap_at_coord(&self, nx: f64, ny: f64) -> Result<ScreenAtTouch, ExpectationFailure> {
        App::tap_at_coord(self, nx, ny).await
    }
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: smix_sdk::TapMode,
        look_for: Duration,
    ) -> Done {
        App::tap_with_mode(self, selector, mode, look_for).await
    }
    async fn clear_user_defaults(&self, bundle_id: &str, keys: &[String]) -> Done {
        App::clear_user_defaults(self, bundle_id, keys).await
    }
    async fn fill(&self, selector: &Selector, text: &str, ask: &smix_sdk::TypedAsk) -> Typed {
        App::fill_with(self, selector, text, ask, smix_driver::TargetLook::usual()).await
    }
    async fn set_text(&self, selector: &Selector, text: &str, ask: &smix_sdk::TypedAsk) -> Typed {
        App::set_text_with(self, selector, text, ask, TargetLook::usual()).await
    }
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Typed {
        App::fill_at(self, point, text, ask, tap).await
    }
    async fn set_text_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &smix_sdk::TypedAsk,
        tap: smix_sdk::PlaceTap,
    ) -> Typed {
        App::set_text_at(self, point, text, ask, tap).await
    }
    async fn press_key(&self, key: KeyName) -> Done {
        App::press_key(self, key).await
    }
    async fn press_key_combo(&self, combo: &smix_input::KeyCombo) -> Done {
        App::press_key_combo(self, combo).await
    }
    async fn scroll(
        &self,
        selector: &Selector,
        direction: SwipeDirection,
        until: &smix_driver::ScrollUntil,
    ) -> Done {
        App::scroll(self, selector, direction, until).await
    }
    async fn wait_for(&self, selector: &Selector, timeout: Duration) -> Done {
        App::wait_for(self, selector, timeout).await.map(|_| ())
    }
    async fn wait_for_not_visible(&self, selector: &Selector, timeout: Duration) -> Done {
        App::wait_for_not_visible(self, selector, timeout).await
    }
    async fn assert_visible(&self, selector: &Selector) -> Done {
        App::assert_visible(self, selector, smix_driver::TargetLook::usual()).await
    }
    async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        App::find(self, selector).await
    }
    async fn look(
        &self,
        selector: &Selector,
    ) -> Result<smix_driver::absence::Look, ExpectationFailure> {
        App::look(self, selector).await
    }
    async fn absent(
        &self,
        selector: &Selector,
        bound: Duration,
    ) -> Result<smix_driver::absence::Gone, ExpectationFailure> {
        App::absent(self, selector, bound).await
    }
    async fn launch(&self, bundle_id: &str) -> Done {
        App::launch(self, bundle_id).await
    }
    async fn stop_and_read(
        &self,
        bundle_id: &str,
    ) -> Result<smix_sdk::lifecycle_read::StopRead, ExpectationFailure> {
        App::stop_and_read(self, bundle_id).await
    }
    async fn launch_fresh(
        &self,
        bundle_id: &str,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
        launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        App::launch_fresh(
            self,
            bundle_id,
            clear_state,
            clear_keychain,
            app_path,
            launch_arguments,
        )
        .await
    }
    async fn open_url(&self, url: &str) -> Done {
        App::open_url(self, url).await
    }
    async fn reset_app_data_at(&self, url: &str) -> Done {
        App::reset_app_data_at(self, url).await
    }
    async fn send_push(&self, bundle_id: &str, apns_json_path: &str) -> Done {
        App::send_push(self, bundle_id, apns_json_path).await
    }
    async fn system_popups(&self) -> Result<Vec<smix_sdk::SystemPopup>, ExpectationFailure> {
        App::system_popups(self).await
    }
    async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        App::system_popup_action(self, popup_id, button_id).await
    }
    async fn foreground_and_read(
        &self,
        bundle_id: &str,
        front: Option<&str>,
    ) -> Result<smix_sdk::lifecycle_read::LaunchRead, ExpectationFailure> {
        App::foreground_and_read(self, bundle_id, front).await
    }
    async fn launch_and_read(
        &self,
        opts: &LaunchAppOptions,
    ) -> Result<smix_sdk::lifecycle_read::Launched, ExpectationFailure> {
        App::launch_and_read(self, opts).await
    }
    async fn swipe_at_coord(&self, from: (f64, f64), to: (f64, f64)) -> Done {
        super::refused::swipe(App::swipe_at_coord(self, from, to).await, from, to)
    }
    async fn pinch(&self, pinch: &smix_input::Pinch) -> Done {
        App::pinch(self, pinch).await
    }
    async fn drag(&self, drag: &smix_input::Drag) -> Done {
        App::drag(self, drag).await
    }
    async fn mouse(&self, mouse: &smix_input::Mouse) -> Done {
        App::mouse(self, mouse).await
    }
    async fn set_window_size(&self, app_id: Option<&str>, size: smix_input::WindowSize) -> Done {
        App::set_window_size(self, app_id, size).await
    }
    async fn window_bounds(
        &self,
        app_id: Option<&str>,
    ) -> Result<smix_input::WindowBounds, ExpectationFailure> {
        App::window_bounds(self, app_id).await
    }
    async fn scroll_screen(&self, direction: SwipeDirection) -> Done {
        App::scroll_screen(self, direction).await
    }
    async fn hide_keyboard(&self) -> Done {
        App::hide_keyboard(self).await
    }
    async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure> {
        App::screenshot(self).await
    }
    async fn capture_frame(&self) -> Result<smix_sdk::CapturedFrame, ExpectationFailure> {
        App::capture_bgra(self).await
    }
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        App::tree(self).await
    }
    async fn place_tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        smix_driver::Places::tree(self).await
    }
    async fn clear_app_data(&self) -> Done {
        App::clear_app_data(self).await.map(|_wall_ms| ())
    }
    async fn clear_app_data_with_launch(
        &self,
        launch_args: &[String],
        launch_env: &std::collections::BTreeMap<String, String>,
    ) -> Done {
        App::clear_app_data_with_launch(self, launch_args, launch_env)
            .await
            .map(|_wall_ms| ())
    }
    async fn set_clipboard(&self, text: &str) -> Done {
        App::set_clipboard(self, text).await
    }
    async fn get_clipboard(&self) -> Result<String, ExpectationFailure> {
        App::get_clipboard(self).await
    }
    async fn paste_text(&self, text: Option<&str>, ask: &smix_sdk::TypedAsk) -> Typed {
        App::paste_text(self, text, ask).await
    }
    async fn copy_text_from(&self, selector: &Selector) -> Done {
        App::copy_text_from(self, selector, TargetLook::usual()).await
    }
    async fn double_tap(&self, selector: &Selector, look_for: Duration) -> Done {
        App::double_tap(self, selector, look_for).await
    }
    async fn double_tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        App::double_tap_at_coord(self, nx, ny).await
    }
    async fn long_press_at_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        App::long_press_at_coord(self, nx, ny, duration_ms).await
    }
    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        look_for: Duration,
    ) -> Done {
        App::tap_burst(self, selector, times, interval_ms, hold_ms, look_for).await
    }
    async fn go_back(&self) -> Done {
        App::go_back(self).await
    }
    async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Done {
        App::long_press(self, selector, duration, look_for).await
    }
    async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure> {
        App::long_press_capturing(self, selector, duration, look_for).await
    }
    async fn set_location(&self, latitude: f64, longitude: f64) -> Done {
        App::set_location(self, latitude, longitude).await
    }
    async fn clear_location(&self) -> Done {
        App::clear_location(self).await
    }
    async fn travel(&self, points: &[(f64, f64)], speed_mps: Option<f64>) -> Done {
        App::travel(self, points, speed_mps).await
    }
    async fn set_permissions(
        &self,
        bundle_id: &str,
        permissions: &[(Permission, PermissionAction)],
    ) -> Done {
        App::set_permissions(self, bundle_id, permissions).await
    }
    async fn add_media(&self, paths: &[String]) -> Done {
        App::add_media(self, paths).await
    }
    async fn set_orientation(&self, orientation: smix_sdk::MaestroOrientation) -> Done {
        App::set_orientation(self, orientation).await
    }
    async fn set_posture(&self, posture: smix_sdk::Posture) -> Done {
        App::set_posture(self, posture).await
    }
    async fn rotate_crown(&self, rotations: f64, velocity: Option<f64>) -> Done {
        App::rotate_crown(self, rotations, velocity).await
    }
    async fn start_recording(&self, path: &str) -> Done {
        App::start_recording(self, path).await
    }
    async fn stop_recording(&self) -> Done {
        App::stop_recording(self).await
    }
    async fn assert_screenshot(
        &self,
        check: &smix_sdk::ScreenshotCheck<'_>,
    ) -> Result<smix_sdk::AssertScreenshotOutcome, ExpectationFailure> {
        App::assert_screenshot(self, check).await
    }
}

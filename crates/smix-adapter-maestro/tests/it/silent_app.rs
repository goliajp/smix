//! A mock app that answers every call with success, for tests that run a
//! whole flow; what `find` sees and whether `assertVisible` may fail can
//! be set.

use async_trait::async_trait;
use smix_adapter_maestro::AppLike;
use smix_driver::absence::{Gone, Look};
use smix_driver::looked::Unverified;
use smix_sdk::lifecycle_read::{LaunchRead, Launched, StopRead};
use smix_sdk::{ExpectationFailure, KeyName, Selector, SwipeDirection};
use std::sync::Mutex;
use std::time::Duration;

#[path = "silent_app_touches.rs"]
mod touches;
pub(crate) use touches::{Tapped, Touch};
use touches::{missed, not_found};

#[derive(Default)]
pub(crate) struct SilentMockApp {
    /// Captures fail-path env (e.g. SMIX_APP_PATH_* unset) signals that
    /// some corpus warnings are expected and acceptable.
    pub(crate) last_warning_count: Mutex<usize>,
    /// What `find` sees, by `describe_selector`; nothing by default.
    pub(crate) on_screen: Vec<String>,
    /// `assertVisible` and a wait fail for what is not on screen.
    pub(crate) asserts_fail: bool,
    /// The waits and looks asked for, in order.
    pub(crate) calls: Mutex<Vec<String>>,
    /// What a launch, or a bringing to the front, reads back other than
    /// the app in front; in front by default.
    pub(crate) launch_read: Option<Unverified>,
    /// What a stop reads back other than the app ended; ended by default.
    pub(crate) stop_read: Option<Unverified>,
    /// The launches, bringings to the front, stops and fresh launches
    /// asked for, in order, each with the app it was for.
    pub(crate) lifecycle: Mutex<Vec<String>>,
    /// Looked for, by `describe_selector`, on a screen without the app.
    pub(crate) unread: Vec<String>,
    /// `tree` answers the status bar alone; it fails by default.
    pub(crate) tree_unread: bool,
    /// After this many looks on a screen without the app, what is in
    /// `unread` is seen; never by default.
    pub(crate) read_after: Option<u32>,
    /// The looks that read a screen without the app so far.
    pub(crate) unread_looks: Mutex<u32>,
    /// What `tree` answers when set, ahead of `tree_unread`.
    pub(crate) screen: Option<smix_sdk::A11yNode>,
    /// How long a read of `screen` takes.
    pub(crate) tree_takes: Duration,
    /// When each read of `screen` began.
    pub(crate) tree_reads: Mutex<Vec<tokio::time::Instant>>,
    /// Ids a tap by id does not find.
    pub(crate) by_id_absent: Vec<String>,
    /// Taps, by `describe_selector`, whose touch lands beside the target:
    /// they fail `TAP_MISSED`, read back as not landed.
    pub(crate) missed: Vec<String>,
    /// What every touch on an element fails with, sent nothing.
    pub(crate) refuses: Option<ExpectationFailure>,
    /// What the first touch asked for fails with, sent nothing.
    pub(crate) refuses_once: Mutex<Option<ExpectationFailure>>,
    /// This many touches are let through before `refuses` holds.
    pub(crate) refuses_after: usize,
    /// A refused touch is refused only once it looked as long as it may.
    pub(crate) looks_it_out: bool,
    /// Whether the stand-in is an Android device; an iOS one by default.
    pub(crate) android: bool,
    /// How far what `screen` holds has moved at each read of it.
    pub(crate) slides: f64,
    /// Every tap by selector and by id asked for, in order.
    pub(crate) taps: Mutex<Vec<Tapped>>,
    /// How long each gesture but a plain tap was told to look, in order.
    pub(crate) looks: Mutex<Vec<(&'static str, Duration)>>,
    /// Every touch a device would have received, from any entry, in order.
    pub(crate) touches: Mutex<Vec<Touch>>,
}

/// The status bar alone: a tree read right after a launch on Android.
fn status_bar_only() -> smix_sdk::A11yNode {
    serde_json::from_str(
        r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":132},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"system","package":"com.android.systemui"},"children":[]}]}"#,
    )
    .expect("the tree parses")
}

impl SilentMockApp {
    fn read_of_launch(&self, front: &str) -> LaunchRead {
        LaunchRead {
            read_once: self.launch_read.is_none(),
            verdict: self.launch_read.clone().map_or(Ok(()), Err),
            running: Some(front.to_string()),
            front: Some(front.to_string()),
            read_through: vec!["the stand-in"],
            over: None,
            took: Duration::ZERO,
        }
    }

    fn shows(&self, verb: &str, selector: &Selector) -> bool {
        let said = smix_sdk::describe_selector(selector);
        let seen = self.on_screen.contains(&said);
        self.calls.lock().unwrap().push(format!("{verb} {said}"));
        seen
    }
}

#[async_trait]
impl AppLike for SilentMockApp {
    // The corpus is maestro's own iOS-first sample set; a `platform:`
    // condition in it is read against the platform it was written for.
    fn platform(&self) -> smix_driver::Platform {
        if self.android {
            smix_driver::Platform::Android
        } else {
            smix_driver::Platform::Ios
        }
    }
    // iOS: the tree is in points already.
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(1.0)
    }
    async fn tap(&self, selector: &Selector, look_for: Duration) -> Result<(), ExpectationFailure> {
        let said = smix_sdk::describe_selector(selector);
        self.tapped(false, said.clone(), look_for).await?;
        if self.missed.contains(&said) {
            return Err(missed(&said));
        }
        self.touched("tap", selector);
        Ok(())
    }
    async fn tap_xcui(&self, id: &str, look_for: Duration) -> Result<(), ExpectationFailure> {
        self.tapped(true, id.to_string(), look_for).await?;
        if self.by_id_absent.iter().any(|a| a == id) {
            return Err(not_found(id));
        }
        if self
            .missed
            .contains(&smix_sdk::describe_selector(&smix_sdk::id(id)))
        {
            return Err(missed(id));
        }
        // as a runner answers: an element found where no touch reaches it,
        // and with nothing to scroll it into reach, is not tapped
        let by_id = smix_sdk::id(id);
        if self
            .screen
            .as_ref()
            .is_some_and(|screen| smix_driver::what_keeps_a_touch_off(screen, &by_id).is_some())
        {
            return Err(not_found(id).sent_no_touch(smix_sdk::WhyUntouched::OutOfReach));
        }
        self.touched("tap_by_id", &by_id);
        Ok(())
    }
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        _: smix_sdk::TapMode,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.looked("tap_with_mode", look_for).await?;
        self.touched("tap_with_mode", selector);
        Ok(())
    }
    async fn clear_user_defaults(&self, _: &str, _: &[String]) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn find_by_text_ocr(
        &self,
        _: &str,
        _: &[String],
    ) -> Result<smix_sdk::OcrRead, ExpectationFailure> {
        Ok(smix_sdk::OcrRead::Absent)
    }
    async fn webview_eval(&self, _: &str) -> Result<serde_json::Value, ExpectationFailure> {
        // SilentMockApp: webview_eval not used in corpus_full yaml coverage.
        Ok(serde_json::Value::Null)
    }
    async fn tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        self.touched_at("tap_at_coord", nx, ny);
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn double_tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        self.touched_at("double_tap_at_coord", nx, ny);
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn long_press_at_coord(
        &self,
        nx: f64,
        ny: f64,
        _duration_ms: u64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
        self.touched_at("long_press_at_coord", nx, ny);
        Ok(smix_driver::ScreenAtTouch::Unseen)
    }
    async fn fill(
        &self,
        _: &Selector,
        _: &str,
        _: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn set_text(
        &self,
        _: &Selector,
        _: &str,
        _: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn fill_at(
        &self,
        _: (f64, f64),
        _: &str,
        _: &smix_sdk::TypedAsk,
        _: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn set_text_at(
        &self,
        _: (f64, f64),
        _: &str,
        _: &smix_sdk::TypedAsk,
        _: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn press_key(&self, _: KeyName) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn scroll(
        &self,
        _: &Selector,
        _: SwipeDirection,
        _: &smix_driver::ScrollUntil,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn wait_for(&self, selector: &Selector, _: Duration) -> Result<(), ExpectationFailure> {
        self.assert_visible(selector).await
    }
    async fn wait_for_not_visible(
        &self,
        selector: &Selector,
        _: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.shows("wait_for_not_visible", selector);
        Ok(())
    }
    async fn assert_visible(&self, selector: &Selector) -> Result<(), ExpectationFailure> {
        if self.shows("assert_visible", selector) || !self.asserts_fail {
            return Ok(());
        }
        Err(ExpectationFailure::new(smix_sdk::FailureInit {
            message: format!("{} is not on screen", smix_sdk::describe_selector(selector)),
            ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::DriverError.usual_cause())
        }))
    }
    async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        if self.unread.contains(&smix_sdk::describe_selector(selector)) {
            // as `App::find`: a screen without the app is looked at again
            let absent = smix_driver::absence::now_with(selector, || self.look(selector)).await?;
            return Ok(!absent);
        }
        // nothing on screen by default, so a `when.visible` subflow is skipped
        Ok(self.shows("find", selector))
    }
    async fn look(&self, selector: &Selector) -> Result<Look, ExpectationFailure> {
        if self.unread.contains(&smix_sdk::describe_selector(selector)) {
            self.shows("look", selector);
            let mut looks = self.unread_looks.lock().unwrap();
            if self.read_after.is_some_and(|n| *looks >= n) {
                return Ok(Look::Seen);
            }
            *looks += 1;
            return Ok(Look::missing_from(&status_bar_only()));
        }
        self.find(selector).await.map(Look::from_found)
    }
    async fn absent(
        &self,
        selector: &Selector,
        bound: Duration,
    ) -> Result<Gone, ExpectationFailure> {
        if self.unread.contains(&smix_sdk::describe_selector(selector)) {
            return smix_driver::absence::wait_with(selector, bound, || self.look(selector)).await;
        }
        let first_read_look = !self.find(selector).await?;
        if !first_read_look {
            self.wait_for_not_visible(selector, bound).await?;
        }
        Ok(Gone {
            first_read_look,
            application_windows: None,
            unread_looks: 0,
        })
    }
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        if let Some(screen) = &self.screen {
            self.tree_reads
                .lock()
                .unwrap()
                .push(tokio::time::Instant::now());
            tokio::time::sleep(self.tree_takes).await;
            let read = self.tree_reads.lock().unwrap().len();
            let mut screen = screen.clone();
            touches::slide(&mut screen, self.slides * read as f64);
            return Ok(screen);
        }
        if self.tree_unread {
            return Ok(status_bar_only());
        }
        Err(ExpectationFailure::new(smix_sdk::FailureInit {
            message: "a stand-in has no tree".into(),
            ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::DriverError.usual_cause())
        }))
    }
    async fn launch(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn stop_and_read(&self, app: &str) -> Result<StopRead, ExpectationFailure> {
        self.lifecycle.lock().unwrap().push(format!("stop {app}"));
        Ok(StopRead {
            read_once: self.stop_read.is_none(),
            verdict: self.stop_read.clone().map_or(Ok(()), Err),
            read_through: "the stand-in",
            took: Duration::ZERO,
        })
    }
    async fn launch_fresh(
        &self,
        app: &str,
        clear_state: bool,
        clear_keychain: bool,
        _: Option<&str>,
        _: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        self.lifecycle.lock().unwrap().push(format!(
            "launch fresh {app} state {clear_state} keychain {clear_keychain}"
        ));
        Ok(Vec::new())
    }
    async fn open_url(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn reset_app_data_at(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn system_popups(&self) -> Result<Vec<smix_sdk::SystemPopup>, ExpectationFailure> {
        Ok(Vec::new())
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
        app: &str,
        front: Option<&str>,
    ) -> Result<LaunchRead, ExpectationFailure> {
        let front = front.unwrap_or(app);
        self.lifecycle
            .lock()
            .unwrap()
            .push(format!("foreground {app} front {front}"));
        Ok(self.read_of_launch(front))
    }
    async fn launch_and_read(
        &self,
        opts: &smix_sdk::LaunchAppOptions,
    ) -> Result<Launched, ExpectationFailure> {
        let front = opts.front.as_deref().unwrap_or(&opts.bundle_id);
        self.lifecycle.lock().unwrap().push(format!(
            "launch {} front {front} state {} keychain {}",
            opts.bundle_id, opts.clear_state, opts.clear_keychain
        ));
        Ok(Launched {
            warnings: Vec::new(),
            read: self.read_of_launch(front),
        })
    }
    async fn pinch(&self, _: &smix_input::Pinch) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn drag(&self, _: &smix_input::Drag) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn swipe_at_coord(&self, _: (f64, f64), _: (f64, f64)) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn scroll_screen(&self, _: SwipeDirection) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure> {
        Ok(b"PNG-MOCK".to_vec())
    }
    async fn set_clipboard(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn get_clipboard(&self) -> Result<String, ExpectationFailure> {
        Ok(String::new())
    }
    async fn paste_text(
        &self,
        _: Option<&str>,
        _: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn copy_text_from(&self, _: &Selector) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn tap_burst(
        &self,
        selector: &Selector,
        _times: u32,
        _interval_ms: Option<u32>,
        _hold_ms: Option<u32>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.looked("tap_burst", look_for).await?;
        self.touched("tap_burst", selector);
        Ok(())
    }

    async fn double_tap(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.looked("double_tap", look_for).await?;
        self.in_the_tree(selector)?;
        self.touched("double_tap", selector);
        Ok(())
    }
    async fn go_back(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn long_press(
        &self,
        selector: &Selector,
        _: Duration,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.looked("long_press", look_for).await?;
        self.in_the_tree(selector)?;
        self.touched("long_press", selector);
        Ok(())
    }
    async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure> {
        self.looked("long_press_capturing", look_for).await?;
        self.touched("long_press_capturing", selector);
        Ok(touches::press_capture(duration))
    }
    async fn set_location(&self, _: f64, _: f64) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn clear_location(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn travel(&self, _: &[(f64, f64)], _: Option<f64>) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_permissions(
        &self,
        _: &str,
        _: &[(
            smix_sdk::device_control::Permission,
            smix_sdk::PermissionAction,
        )],
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn add_media(&self, _: &[String]) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_orientation(
        &self,
        _: smix_sdk::MaestroOrientation,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn start_recording(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn stop_recording(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn assert_screenshot(
        &self,
        _check: &smix_sdk::ScreenshotCheck<'_>,
    ) -> Result<smix_sdk::AssertScreenshotOutcome, ExpectationFailure> {
        // SilentMockApp does not decode the screenshot — c6 fixture
        // `assert_screenshot_basic.yaml` validates parser+adapter wire,
        // not the SDK dhash path (covered by SDK lib unit tests).
        Ok(smix_sdk::AssertScreenshotOutcome::Matched { hamming: 0 })
    }
}

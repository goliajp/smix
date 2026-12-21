//! A mock app that answers every call with success, for tests that run a
//! whole flow; what `find` sees and whether `assertVisible` may fail can
//! be set.

use async_trait::async_trait;
use smix_adapter_maestro::AppLike;
use smix_driver::absence::{Gone, Look};
use smix_sdk::{ExpectationFailure, KeyName, Selector, SwipeDirection};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct SilentMockApp {
    /// Captures fail-path env (e.g. SMIX_APP_PATH_* unset) signals that
    /// some corpus warnings are expected and acceptable.
    pub(crate) last_warning_count: Mutex<usize>,
    /// What `find` sees, by `describe_selector`; nothing by default.
    pub(crate) on_screen: Vec<String>,
    /// `assertVisible` fails for what is not on screen.
    pub(crate) asserts_fail: bool,
    /// The waits and looks asked for, in order.
    pub(crate) calls: Mutex<Vec<String>>,
    /// What `terminate` says when the stop was not read back.
    pub(crate) stop_not_read: Option<String>,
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
    /// Ids a tap by id does not find.
    pub(crate) by_id_absent: Vec<String>,
    /// Every tap by selector and by id, in order.
    pub(crate) taps: Mutex<Vec<Tapped>>,
}

/// One tap asked for: `by_id` is a tap by id, else by selector.
#[derive(Debug, Clone)]
pub(crate) struct Tapped {
    pub(crate) by_id: bool,
    pub(crate) target: String,
    pub(crate) look_for: Duration,
    pub(crate) at: tokio::time::Instant,
}

/// The status bar alone: a tree read right after a launch on Android.
fn status_bar_only() -> smix_sdk::A11yNode {
    serde_json::from_str(
        r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":132},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"system","package":"com.android.systemui"},"children":[]}]}"#,
    )
    .expect("the tree parses")
}

impl SilentMockApp {
    fn shows(&self, verb: &str, selector: &Selector) -> bool {
        let said = smix_sdk::describe_selector(selector);
        let seen = self.on_screen.contains(&said);
        self.calls.lock().unwrap().push(format!("{verb} {said}"));
        seen
    }

    fn tapped(&self, by_id: bool, target: String, look_for: Duration) {
        self.taps.lock().unwrap().push(Tapped {
            by_id,
            target,
            look_for,
            at: tokio::time::Instant::now(),
        });
    }
}

#[async_trait]
impl AppLike for SilentMockApp {
    // The corpus is maestro's own iOS-first sample set; a `platform:`
    // condition in it is read against the platform it was written for.
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }
    // iOS: the tree is in points already.
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(1.0)
    }
    async fn tap(&self, selector: &Selector, look_for: Duration) -> Result<(), ExpectationFailure> {
        self.tapped(false, smix_sdk::describe_selector(selector), look_for);
        Ok(())
    }
    async fn tap_xcui(&self, id: &str, look_for: Duration) -> Result<(), ExpectationFailure> {
        self.tapped(true, id.to_string(), look_for);
        if self.by_id_absent.iter().any(|a| a == id) {
            return Err(ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::ElementNotFound),
                message: format!("tap_by_id: element not found — id=\"{id}\""),
                ..smix_sdk::FailureInit::caused_by(
                    smix_sdk::FailureCode::ElementNotFound.usual_cause(),
                )
            }));
        }
        Ok(())
    }
    async fn tap_with_mode(
        &self,
        _: &Selector,
        _: smix_sdk::TapMode,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn clear_user_defaults(&self, _: &str, _: &[String]) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn find_by_text_ocr(
        &self,
        _: &str,
        _: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure> {
        Ok(None)
    }
    async fn webview_eval(&self, _: &str) -> Result<serde_json::Value, ExpectationFailure> {
        // SilentMockApp: webview_eval not used in corpus_full yaml coverage.
        Ok(serde_json::Value::Null)
    }
    async fn tap_at_coord(
        &self,
        _: f64,
        _: f64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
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
        _nx: f64,
        _ny: f64,
        _duration_ms: u64,
    ) -> Result<smix_driver::ScreenAtTouch, ExpectationFailure> {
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
    async fn wait_for(&self, _: &Selector, _: Duration) -> Result<(), ExpectationFailure> {
        Ok(())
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
            return Ok(screen.clone());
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
    async fn terminate(&self, _: &str) -> Result<Option<String>, ExpectationFailure> {
        Ok(self.stop_not_read.clone())
    }
    async fn launch_fresh(
        &self,
        _: &str,
        _: bool,
        _: bool,
        _: Option<&str>,
        _: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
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
    async fn foreground(&self, _: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn launch_app_with_options(
        &self,
        _: &smix_sdk::LaunchAppOptions,
    ) -> Result<Vec<String>, ExpectationFailure> {
        Ok(Vec::new())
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
        _selector: &Selector,
        _times: u32,
        _interval_ms: Option<u32>,
        _hold_ms: Option<u32>,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }

    async fn double_tap(&self, _: &Selector) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn go_back(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn long_press(&self, _: &Selector, _: Duration) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn long_press_capturing(
        &self,
        _: &Selector,
        duration: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure> {
        Ok(smix_sdk::PressCapture {
            timing: smix_driver::PressTiming {
                sent_ms: 1_000,
                received_ms: 1_400 + duration.as_millis() as u64,
                latest_down_offset_ms: 300,
                earliest_up_offset_ms: 300 + duration.as_millis() as u64,
                handler_wall_ms: 400 + duration.as_millis() as u64,
            },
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

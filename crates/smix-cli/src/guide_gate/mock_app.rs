use super::*;
use smix_driver::absence::Gone;

#[async_trait::async_trait]
impl AppLike for MockApp {
    // Android, but for a script written for Android alone: the platform
    // `a_configured_launch_activity_reaches_the_device` resolves against.
    fn platform(&self) -> smix_driver::Platform {
        self.screen.platform()
    }
    // Answers as a phone at 420 dpi would, as `platform()` mostly does — so a
    // guide example's bounds are converted the way an Android run would.
    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        Ok(2.625)
    }
    async fn tap(
        &self,
        selector: &Selector,
        _look_for: std::time::Duration,
    ) -> Result<(), ExpectationFailure> {
        self.record(MockCall::Tap(selector.clone()));
        Ok(())
    }
    async fn tap_xcui(
        &self,
        id: &str,
        _look_for: std::time::Duration,
    ) -> Result<(), ExpectationFailure> {
        self.record(MockCall::TapXcui(id.to_string()));
        Ok(())
    }
    async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: smix_sdk::TapMode,
        _look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.record(MockCall::TapWithMode(selector.clone(), mode));
        Ok(())
    }
    async fn tap_burst(
        &self,
        _selector: &Selector,
        _times: u32,
        _interval_ms: Option<u32>,
        _hold_ms: Option<u32>,
        _look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }

    async fn double_tap(
        &self,
        selector: &Selector,
        _look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.record(MockCall::DoubleTap(selector.clone()));
        Ok(())
    }
    async fn long_press(
        &self,
        selector: &Selector,
        _duration: Duration,
        _look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.record(MockCall::LongPress(selector.clone()));
        Ok(())
    }
    async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        _look_for: Duration,
    ) -> Result<smix_sdk::PressCapture, ExpectationFailure> {
        self.record(MockCall::LongPress(selector.clone()));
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

    async fn clear_user_defaults(
        &self,
        _bundle_id: &str,
        _keys: &[String],
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn tap_at_coord(
        &self,
        _nx: f64,
        _ny: f64,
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
    /// Always a hit, centred.
    ///
    /// `None` means "the text is not on screen", which is a fact about
    /// a device this gate does not have. Answering it would report
    /// every documented `ocrText:` example as broken and prove nothing
    /// about whether the example is well-formed.
    async fn find_by_text_ocr(
        &self,
        _text: &str,
        _locales: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure> {
        Ok(Some(smix_sdk::OcrFrame {
            nx: 0.5,
            ny: 0.5,
            w: 0.1,
            h: 0.05,
        }))
    }
    /// A tree with one named box in it.
    ///
    /// `swipe: { over: … }` resolves both ends inside a named element,
    /// so it reads the tree — and the default `AppLike::tree` errors,
    /// which made the guide's own `over:` example the one documented
    /// example that could not reach a route. What the box is does not
    /// matter here; that it exists does, because this gate asks whether
    /// a printed example dispatches, not what the screen then did.
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        fn box_named(id: &str, children: Vec<smix_sdk::A11yNode>) -> smix_sdk::A11yNode {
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
                raw_type: "other".into(),
                element_type_raw: 1,
                role: None,
                identifier: Some(id.into()),
                label: None,
                title: None,
                placeholder_value: None,
                value: None,
                text: None,
                bounds: smix_screen::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 400.0,
                    h: 800.0,
                },
                enabled: true,
                selected: false,
                checked: None,
                has_focus: false,
                visible: true,
                children,
            }
        }
        // the anchored examples' anchors are named by their words, and
        // an anchor is read from the tree like any element
        let showing = |words: &str| smix_sdk::A11yNode {
            identifier: None,
            label: Some(words.into()),
            ..box_named(words, Vec::new())
        };
        // `btn-ptz-stop` is the guide's `rememberBounds` /
        // `assertBoundsUnchanged` example, which measures a named
        // element's box the same way; `summary-card` is the element the
        // screenshot examples crop to; `player` is what the pinch examples
        // zoom; `settings_row` is what the hover examples rest on; the
        // mouse-button examples click, wheel and drag on the rest;
        // `weather_widget` is what the drag examples carry.
        let part = self.screen.part(400.0).map(|(id, x)| {
            let mut node = box_named(&id, Vec::new());
            node.bounds.x = x;
            node
        });
        Ok(box_named(
            "root",
            part.into_iter()
                .chain([
                    box_named("view-timeline", Vec::new()),
                    box_named("player", Vec::new()),
                    box_named("btn-ptz-stop", Vec::new()),
                    box_named("summary-card", Vec::new()),
                    box_named("settings_row", Vec::new()),
                    box_named("file_row", Vec::new()),
                    box_named("file_list", Vec::new()),
                    box_named("map", Vec::new()),
                    box_named("card_3", Vec::new()),
                    box_named("done_column", Vec::new()),
                    box_named("split_divider", Vec::new()),
                    box_named("weather_widget", Vec::new()),
                    showing("Settings"),
                    showing("Header bar"),
                    showing("Header"),
                ])
                .collect(),
        ))
    }
    async fn webview_eval(&self, _js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        Ok(serde_json::Value::Null)
    }
    async fn fill(
        &self,
        _selector: &Selector,
        _text: &str,
        _ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn set_text(
        &self,
        _selector: &Selector,
        _text: &str,
        _ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn fill_at(
        &self,
        _point: (f64, f64),
        _text: &str,
        _ask: &smix_sdk::TypedAsk,
        _tap: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn set_text_at(
        &self,
        _point: (f64, f64),
        _text: &str,
        _ask: &smix_sdk::TypedAsk,
        _tap: smix_sdk::PlaceTap,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn press_key(&self, _key: KeyName) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn scroll(
        &self,
        _selector: &Selector,
        _direction: SwipeDirection,
        _until: &smix_driver::ScrollUntil,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn wait_for(
        &self,
        _selector: &Selector,
        _timeout: Duration,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn wait_for_not_visible(
        &self,
        _: &Selector,
        _: Duration,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn absent(&self, _: &Selector, _: Duration) -> Result<Gone, ExpectationFailure> {
        let (first_read_look, application_windows, unread_looks) = (false, None, 0);
        Ok(Gone {
            first_read_look,
            application_windows,
            unread_looks,
        })
    }
    async fn assert_visible(&self, _selector: &Selector) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        let usually = !self.absent.contains(&smix_sdk::describe_selector(selector));
        Ok(self.screen.has(selector).unwrap_or(usually))
    }
    async fn launch(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        self.record(MockCall::Launch(bundle_id.to_string()));
        Ok(())
    }
    async fn stop_and_read(
        &self,
        _bundle_id: &str,
    ) -> Result<smix_sdk::lifecycle_read::StopRead, ExpectationFailure> {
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
        _clear_state: bool,
        _clear_keychain: bool,
        app_path: Option<&str>,
        launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        self.record(MockCall::Launch(format!(
            "{bundle_id} {} {}",
            app_path.unwrap_or(""),
            launch_arguments.join(" ")
        )));
        Ok(vec![])
    }
    async fn open_url(&self, _url: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn reset_app_data_at(&self, _url: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn send_push(&self, _bundle_id: &str, _apns: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn system_popups(&self) -> Result<Vec<smix_sdk::SystemPopup>, ExpectationFailure> {
        Ok(vec![])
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
        Ok(super::mock::in_front(bundle_id))
    }
    async fn launch_and_read(
        &self,
        opts: &smix_sdk::LaunchAppOptions,
    ) -> Result<smix_sdk::lifecycle_read::Launched, ExpectationFailure> {
        self.record(MockCall::Launch(format!("{opts:?}")));
        Ok(smix_sdk::lifecycle_read::Launched {
            warnings: vec![],
            read: super::mock::in_front(&opts.bundle_id),
        })
    }
    async fn pinch(&self, _pinch: &smix_input::Pinch) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn drag(&self, _drag: &smix_input::Drag) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn mouse(&self, _mouse: &smix_input::Mouse) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_window_size(
        &self,
        _app_id: Option<&str>,
        _size: smix_input::WindowSize,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn window_bounds(
        &self,
        _app_id: Option<&str>,
    ) -> Result<smix_input::WindowBounds, ExpectationFailure> {
        Ok(smix_input::WindowBounds {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
            display_width: 1,
            display_height: 1,
        })
    }
    async fn press_key_combo(
        &self,
        _combo: &smix_input::KeyCombo,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn swipe_at_coord(
        &self,
        _from: (f64, f64),
        _to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn scroll_screen(&self, _direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    /// A decodable 1x1 PNG.
    ///
    /// Empty bytes are not "no screenshot", they are a corrupt one:
    /// `waitForAnimationToEnd` decodes what it gets and compares
    /// frames, so an empty vec failed six cookbook examples with a PNG
    /// error that said nothing about the examples.
    async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure> {
        Ok(self.screen.frame())
    }
    async fn set_clipboard(&self, _text: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn get_clipboard(&self) -> Result<String, ExpectationFailure> {
        Ok(String::new())
    }
    async fn paste_text(
        &self,
        _text: Option<&str>,
        _ask: &smix_sdk::TypedAsk,
    ) -> Result<smix_sdk::TypedRead, ExpectationFailure> {
        Ok(smix_sdk::TypedRead::unread("a stand-in reads nothing"))
    }
    async fn copy_text_from(&self, _selector: &Selector) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn go_back(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_location(
        &self,
        _latitude: f64,
        _longitude: f64,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn clear_location(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn travel(
        &self,
        _points: &[(f64, f64)],
        _speed_mps: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_permissions(
        &self,
        _bundle_id: &str,
        _permissions: &[(
            smix_sdk::device_control::Permission,
            smix_sdk::PermissionAction,
        )],
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn add_media(&self, _paths: &[String]) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_orientation(
        &self,
        _orientation: smix_sdk::MaestroOrientation,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn set_posture(&self, _posture: smix_sdk::Posture) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn rotate_crown(
        &self,
        _rotations: f64,
        _velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn start_recording(&self, _path: &str) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn stop_recording(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
    async fn assert_screenshot(
        &self,
        _check: &smix_sdk::ScreenshotCheck<'_>,
    ) -> Result<smix_sdk::AssertScreenshotOutcome, ExpectationFailure> {
        Ok(smix_sdk::AssertScreenshotOutcome::Recorded {
            path: std::path::PathBuf::new(),
        })
    }
}

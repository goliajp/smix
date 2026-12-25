use super::*;
use smix_selector_resolver::failure::WhyUntouched;

#[async_trait]
impl Driver for AndroidDriver {
    fn platform(&self) -> Platform {
        Platform::Android
    }

    fn runner_client(&self) -> Option<&smix_runner_client::HttpRunnerClient> {
        Some(self.runner())
    }

    // No as_ios_driver override — uses default `None` from trait.

    /// Android impl: send the package of the app under test as
    /// `App-Bundle-Id` on every request.
    ///
    /// It does not pin the runner to one app: `/tree` walks every window.
    /// Id lookup needs it (Compose emits `<pkg>:id/<tag>` on some layouts),
    /// and so does telling that the app has no window on screen.
    fn set_target_bundle_id(&mut self, bundle: &str) {
        self.runner.set_target_bundle_id(bundle);
    }

    /// Android impl: attach / clear the `Session-Id` header on every
    /// subsequent request. The runner keeps a session table, but sessions
    /// are optional there: every action route resolves without it.
    fn set_session_id(&mut self, id: Option<String>) {
        match id {
            Some(sid) => self.runner.set_session_id(sid),
            None => self.runner.clear_session_id(),
        }
    }

    // === Sense ===

    async fn tree(&self, include: Option<IncludeScope>) -> Result<A11yNode, ExpectationFailure> {
        // Delegates to Kotlin runner GET /tree (UiAutomator2
        // dumpWindowHierarchy → A11yNode JSON shape). HttpRunnerClient
        // is platform-agnostic; same wire as iOS.
        self.told("tree", self.runner.get_tree(include).await)
            .await
            .map(|t| t.root)
    }

    async fn find(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, ExpectationFailure> {
        // Host-resolve over tree (the Kotlin runner /find route is not
        // needed; the tree dump already contains the whole tree).
        let tree = self.tree(include).await?;
        Ok(resolve_selector(&tree, selector).is_some())
    }

    /// One `/tree`, as `find`; the reading is asked only when nothing
    /// resolved, so a look that finds its target costs what `find` does.
    async fn look(&self, selector: &Selector) -> Result<crate::absence::Look, ExpectationFailure> {
        let tree = self.tree(None).await?;
        if resolve_selector(&tree, selector).is_some() {
            return Ok(crate::absence::Look::Seen);
        }
        Ok(crate::absence::Look::missing_from(&tree))
    }

    async fn find_one(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Option<A11yNode>, ExpectationFailure> {
        let tree = self.tree(include).await?;
        Ok(resolve_selector(&tree, selector).cloned())
    }

    async fn find_all(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Vec<A11yNode>, ExpectationFailure> {
        let tree = self.tree(include).await?;
        Ok(resolve_selector_all(&tree, selector)
            .into_iter()
            .cloned()
            .collect())
    }

    async fn find_norm_coord(
        &self,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure> {
        let tree = self.tree(None).await?;
        AndroidDriver::norm_coord_on(&tree, selector)
    }

    async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        self.ocr_find(text, locales, recognition_level).await
    }

    async fn system_popups(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<Vec<SystemPopup>, ExpectationFailure> {
        // Kotlin /system-popups walks UiAutomation.windows and
        // classifies dialog-shaped TYPE_APPLICATION windows. Returns
        // envelope {popups: [...]} per HttpRunnerClient deserialization.
        self.told("system_popups", self.runner.system_popups(include).await)
            .await
    }

    async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        // Kotlin /system-popup-action re-walks windows + finds
        // popup by id + button by testTag-derived id + UiDevice.click on
        // its bounding box center.
        self.told(
            "system_popup_action",
            self.runner.system_popup_action(popup_id, button_id).await,
        )
        .await
    }

    async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        self.wait_for_inner(selector, timeout, include).await
    }

    async fn tap_for(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        self.tap_inner(selector, include, look_for).await
    }

    /// Found once — read and held still, as a tap is — then touched
    /// `times` times in one request, `interval_ms` apart. One resolve per
    /// touch, the default, read the screen and waited for the target to
    /// hold still before every one, and the gaps ran past what a gesture
    /// gated on "ten taps, each within 1.5 s" allows. What the first touch
    /// is delivered to is judged as a tap is; after it the screen may
    /// change, so the later ones are not.
    async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.tap_burst_inner(selector, times, interval_ms, hold_ms, include, look_for)
            .await
    }

    async fn tap_with_mode(
        &self,
        _selector: &Selector,
        _mode: TapMode,
        _include: Option<IncludeScope>,
        _look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        Err(dispatch_unsupported_err())
    }

    async fn double_tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        self.double_tap_at_point(nx, ny).await
    }

    async fn long_press_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        self.long_press_at_point(nx, ny, duration_ms).await
    }

    async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<crate::ScreenAtTouch, ExpectationFailure> {
        self.tap_at_point(nx, ny).await
    }

    async fn tap_by_id(&self, id: &str, look_for: Duration) -> Result<(), ExpectationFailure> {
        // POST /tap-by-id with {id, lookBoundMs}. Kotlin side finds
        // UiObject2 via By.res(short or fully-qualified) and clicks.
        let answer = self
            .told(
                "tap_by_id",
                self.runner.tap_by_id_within(id, look_for).await,
            )
            .await?;
        if let Some(failure) = crate::by_id_refused::refused(id, &answer) {
            return Err(failure);
        }
        if !answer.ok {
            let by_id = Selector::Id {
                id: id.into(),
                modifiers: smix_selector::Modifiers::default(),
            };
            // the runner says only that no window held it: whether the app
            // was on the screen is the tree's to say
            let screen = self.perceive(None).await?.root;
            let app = self.runner.target_bundle_id();
            let read = crate::absence::missed(app, &screen, &by_id);
            if read.code != FailureCode::ElementNotFound {
                return Err(read);
            }
            // one may be on the screen by the time the tree is read
            let off_screen = resolve_selector(&screen, &by_id).is_none()
                && crate::out_of_reach::is_off_screen(&screen, &by_id);
            let (missed, why) = if off_screen {
                ("off the screen: the element", WhyUntouched::OffScreen)
            } else {
                ("no element", WhyUntouched::NotThere)
            };
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("AndroidDriver::tap_by_id: {missed} with resource-id '{id}'"),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })
            .sent_no_touch(why));
        }
        Ok(())
    }

    async fn double_tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.double_tap_inner(selector, include, look_for).await
    }

    async fn long_press_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::PressTiming, ExpectationFailure> {
        self.long_press_judged_for(selector, duration, include, look_for)
            .await
            .map(|(timing, _)| timing)
    }

    fn set_settle(&mut self, settle: crate::settle::Settle) {
        self.settle = settle;
    }

    fn set_give_up_when_still(&mut self, limit: Option<Duration>) {
        self.give_up_when_still = limit;
    }

    /// Sends `Input-Dispatch-Mode: key-events`, which the runner's
    /// `/input-text` reads: the characters then go only as `input text`
    /// key events, and text that cannot be typed is refused rather than
    /// set on the field.
    fn set_force_key_events(&mut self, force: bool) {
        if force {
            self.runner
                .set_input_dispatch_mode(smix_runner_client::InputDispatchMode::KeyEvents);
        } else {
            self.runner.clear_input_dispatch_mode();
        }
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
        let how = crate::android_input::How::new(ask, clear_first, Entry::Type);
        self.enter_text(selector, text, include, how, look_for)
            .await
    }

    /// [`crate::Driver::fill_at`]: tap the viewport-normalized `point` unless
    /// `tap` says it was tapped, and put `text` through `entry` in the field
    /// whose box holds it; matched only when the runner judged the focus there.
    async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &crate::TypedAsk,
        clear_first: bool,
        entry: Entry,
        tap: crate::PlaceTap,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        let how = crate::android_input::How::new(ask, clear_first, entry);
        self.enter_text_at(point, text, how, tap).await
    }

    async fn set_text(
        &self,
        selector: &Selector,
        text: &str,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<crate::TypedRead, ExpectationFailure> {
        let how = crate::android_input::How::new(ask, clear_first, Entry::Set);
        self.enter_text(selector, text, include, how, look_for)
            .await
    }

    async fn clear(
        &self,
        selector: &Selector,
        ask: &crate::TypedAsk,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::Cleared, ExpectationFailure> {
        self.clear_input(selector, ask, include, look_for).await
    }

    async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        // Kotlin /press-key maps smix KeyName → KeyEvent.KEYCODE_*.
        self.told("press_key", self.runner.press_key(key).await)
            .await
            .map(|_| ())
    }

    /// `true`: there is no stale frame here to check.
    ///
    /// UiAutomator's bounds are the node's live, clipped on-screen
    /// rectangle, and the probe's semantics tree is read from the app at
    /// the moment it is asked. The probe reports layout rather than what
    /// is visible — a row below the screen edge carries its full box —
    /// and that is what the scroll's visible-share rule reads, so it
    /// needs no live query to be told.
    async fn confirm_on_screen(&self, _matched: &[&A11yNode]) -> Result<bool, ExpectationFailure> {
        Ok(true)
    }

    async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        // Both readers here — accessibility and the semantics probe —
        // report physical pixels. The runner says how many make a point.
        let d = self.runner.display().await;
        Ok(self.told("pixels_per_point", d).await?.pixels_per_point)
    }

    async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        let sent = self.runner.swipe_once(direction).await;
        self.told("swipe_once", sent).await
    }

    async fn scroll_screen(&self, s: &smix_input::ScreenScroll) -> Result<(), ExpectationFailure> {
        let sent = self.runner.scroll_screen(s).await;
        self.told("scroll_screen", sent).await
    }

    async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        self.told(
            "swipe_at_norm_coord",
            self.runner.swipe_at_norm_coord(from, to).await,
        )
        .await
    }

    async fn pinch(&self, pinch: &Pinch) -> Result<(), ExpectationFailure> {
        let sent = self.runner.pinch_at_norm_coord(pinch).await;
        self.told("pinch", sent).await
    }

    async fn drag(&self, drag: &Drag) -> Result<(), ExpectationFailure> {
        let sent = self.runner.drag_at_norm_coord(drag).await;
        self.told("drag", sent).await
    }

    async fn mouse(&self, mouse: &Mouse) -> Result<(), ExpectationFailure> {
        let sent = self.runner.mouse_at_norm_coord(mouse).await;
        self.told(&format!("mouse {}", mouse.kind()), sent).await
    }

    async fn set_window_size(
        &self,
        app: Option<&str>,
        size: WindowSize,
    ) -> Result<WindowSize, ExpectationFailure> {
        let set = self.runner.window_size(app, size).await;
        self.told(&format!("set_window_size {size}"), set).await
    }

    async fn window_bounds(&self, app: Option<&str>) -> Result<WindowBounds, ExpectationFailure> {
        self.told("window_bounds", self.runner.window_bounds(app).await)
            .await
    }

    async fn press_key_combo(&self, combo: &KeyCombo) -> Result<(), ExpectationFailure> {
        let sent = self.runner.press_key_combo(combo).await;
        self.told(&format!("press_key_combo {combo}"), sent).await
    }

    async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        self.told("hide_keyboard", self.runner.hide_keyboard().await)
            .await
            .map(|_| ())
    }

    async fn back_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        AndroidDriver::back_saying(self).await
    }

    async fn set_orientation(
        &self,
        orientation: Orientation,
    ) -> Result<crate::turn_read::TurnRead, ExpectationFailure> {
        let turn = self.turn(orientation).await?;
        Ok(crate::turn_read::of_android_runner(turn))
    }

    async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        // the runner starts the package's launcher activity with
        // `--activity-single-top`, the iOS activate semantic; another
        // package current after the start is for the launch read to judge
        let Err(e) = self.runner.foreground_started(bundle_id).await else {
            return Ok(());
        };
        Err(self.failed_as(e, |e| foreground_failure(&e)).await)
    }

    async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        // The Kotlin runner's /webview-eval proxies to the app's shim on
        // :28081 — the emulator's loopback is not the host's, so the
        // direct-bridge method (which dials 127.0.0.1:28080 on the HOST)
        // could never reach an Android app. This comment used to claim
        // the proxy while the code dialed the host port.
        self.told(
            "webview_eval",
            self.runner.webview_eval_via_runner(js).await,
        )
        .await
    }
}

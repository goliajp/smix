use crate::*;

impl App {
    /// Press a key or a combination, and say what was read around it:
    /// for back, on either platform, which reading the runner settled it
    /// by ([`BackPressed::seen`] judges it); on an iPhone or iPad, how any
    /// other key was sent and what had focus before and after; on Android,
    /// nothing for any other key. `typed` is the key as the caller named
    /// it, and how a refusal names it. What [`KeyRead::seen`] makes of the
    /// reading is noted in [`Self::last_read`].
    pub async fn press_key_saying(
        &self,
        asked: &KeyAsked,
        typed: &str,
    ) -> Result<KeyRead, ExpectationFailure> {
        self.unnoted();
        let pressed = smix_driver::press_key_read(self.driving()?, asked, typed).await?;
        self.noted("press_key", pressed.seen())?;
        Ok(pressed)
    }

    /// Wait until the selector is NOT visible. Dual of [`Self::wait_for`]:
    /// `Ok` at the first look that does not find it on a screen that held
    /// the app ([`smix_driver::absence`]). Returns `AssertionFailed` if the
    /// element is still visible after `timeout`, `ScreenNotRead` if the
    /// last look read a screen without the app.
    ///
    /// The assertion+sense composite is a core platform capability,
    /// not adapter-only synthesis. Maps to maestro yaml
    /// `extendedWaitUntil: { notVisible: ... , timeout: N }`.
    pub async fn wait_for_not_visible(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), ExpectationFailure> {
        absence_must_be_looked_for("waitForNotVisible", selector)?;
        // Delegated rather than looped here. `App::find` is already a
        // pass-through to the driver's, so this held a second copy of
        // the same poll — and it was the only copy, which is why the
        // CLI could wait for an element to appear and not for one to
        // leave.
        self.driving()?
            .wait_for_not_visible(selector, timeout)
            .await
    }

    /// [`Self::wait_for_not_visible`], saying how the wait ended: whether
    /// the first read look found it gone, the deciding look's count of
    /// application windows, and how many looks read a screen without the app.
    pub async fn absent(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<smix_driver::absence::Gone, ExpectationFailure> {
        absence_must_be_looked_for("waitForNotVisible", selector)?;
        smix_driver::absence::wait(self.driving()?, selector, timeout).await
    }

    /// Assert the current screenshot matches a recorded baseline PNG.
    /// Maestro `assertScreenshot: <baseline-path>`.
    ///
    /// The capture is cropped to `check.crop` first, when there is one;
    /// everything after judges the cropped image.
    ///
    /// **Baseline lifecycle**:
    /// - Baseline missing → write the (cropped) capture + return
    ///   `Recorded { path }` (auto-record default).
    /// - `SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD=1` env → strict mode:
    ///   missing baseline = `DriverError`.
    /// - Baseline present → [`ScreenshotCompare::Hash`] passes as
    ///   `Matched { hamming }`, [`ScreenshotCompare::Pixels`] as
    ///   `MatchedPixels { percent }`; otherwise `AssertionFailed`.
    pub async fn assert_screenshot(
        &self,
        check: &ScreenshotCheck<'_>,
    ) -> Result<AssertScreenshotOutcome, ExpectationFailure> {
        let png = self.screenshot().await?;
        // CLI-injected config wins; a non-CLI caller with no injection
        // falls back to the SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD env
        // presence check.
        let strict = self
            .assert_screenshot_strict
            .unwrap_or_else(|| std::env::var_os("SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD").is_some());
        assert_screenshot_inner(&png, check, strict)
    }

    /// Assert that the selector is NOT visible: `Ok` at the first look that
    /// does not find it, `AssertionFailed` when it is still there at the
    /// end of `look_for`, zero being one look. Dual of
    /// [`Self::assert_visible`].
    pub async fn assert_not_visible(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        absence_must_be_looked_for("expect.toNotBeVisible", selector)?;
        self.driving()?
            .wait_for_not_visible(selector, look_for)
            .await
            .map_err(|e| {
                if e.code != FailureCode::AssertionFailed {
                    return e;
                }
                let mut f = ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::AssertionFailed),
                    message: format!(
                        "expect.toNotBeVisible: element is visible — {} ({})",
                        describe_selector(selector),
                        target_looked::for_how_long(look_for)
                    ),
                    selector: Some(selector.clone()),
                    ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
                });
                f.unread_looks = e.unread_looks;
                f
            })
    }

    /// Write `text` to the device's general pasteboard. Maps to maestro
    /// yaml `setClipboard: "literal"`.
    ///
    /// Goes through the device backend, host side and with an explicit
    /// UDID — `simctl pbcopy` for a simulator, `devicectl device
    /// pasteboard copy` for a registered iPhone — rather than a runner
    /// route. Android refuses by name: its clipboard serves only the
    /// focused app.
    pub async fn set_clipboard(&self, text: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .pasteboard_set(udid, text)
            .await
            .map_err(simctl_to_failure)
    }

    /// Read the device's general pasteboard through the device backend
    /// (`simctl pbpaste`, or `devicectl device pasteboard paste` for a
    /// registered iPhone). The raw string; empty when it holds no text.
    pub async fn get_clipboard(&self) -> Result<String, ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .pasteboard_get(udid)
            .await
            .map_err(simctl_to_failure)
    }

    /// Paste `text` into the currently-focused input field.
    /// Maps maestro yaml `pasteText: "literal"` (text-bearing form) and
    /// bare `- pasteText` (None form, reads current clipboard first).
    ///
    /// Both forms preserve the clipboard side-effect maestro yaml users
    /// implicitly rely on (literal form writes clipboard so the post-flow
    /// pasteboard mirrors the typed text — same as native "paste from
    /// clipboard" UX).
    pub async fn paste_text(
        &self,
        text: Option<&str>,
        ask: &smix_driver::TypedAsk,
    ) -> Result<smix_driver::TypedRead, ExpectationFailure> {
        self.unnoted();
        let to_type = match text {
            Some(t) => {
                self.set_clipboard(t).await?;
                t.to_string()
            }
            None => self.get_clipboard().await?,
        };
        self.fill_as("paste_text", &focused(), &to_type, ask, Duration::ZERO)
            .await
    }

    /// Double-tap an element. Maps to maestro yaml
    /// `doubleTapOn: <selector>`. Backed by XCUIElement.doubleTap() on
    /// the swift sim side. The element is looked for for `look_for`, zero
    /// being one look.
    pub async fn double_tap(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.ledger.record_tap(
            now_ms(),
            Some(format!("double:{}", describe_selector(selector))),
        );
        self.driving()?.double_tap(selector, None, look_for).await
    }

    /// Long-press an element for `duration`. Maps to maestro yaml
    /// `longPressOn` (optional `duration:` ms, default 500 on the
    /// adapter side). The element is looked for for `look_for`, zero
    /// being one look.
    pub async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.ledger.record_tap(
            now_ms(),
            Some(format!(
                "longpress({}ms):{}",
                duration.as_millis(),
                describe_selector(selector)
            )),
        );
        // The driver reports when the touch was held; on its own that
        // is not something a caller can act on, so it is surfaced
        // where it becomes usable — paired with frames, in
        // `long_press_capturing`.
        self.driving()?
            .long_press_for(selector, duration, None, look_for)
            .await
            .map(|_timing| ())
    }

    /// Long-press an element while capturing frames of the held state.
    ///
    /// The two halves run on different transports on purpose. The press
    /// goes to the runner, and every runner route that touches
    /// XCUITest queues behind an in-flight gesture — a `/tree` sent one
    /// second into a four-second press was measured returning only
    /// after the press ended. So the frames come from `simctl`, which
    /// does not go through XCUITest and answers while the runner is
    /// occupied.
    ///
    /// Each frame is judged against the interval the touch was
    /// provably down for, and frames that cannot be placed inside it
    /// say so. Handing back an unjudged frame is what this exists to
    /// stop: a consumer who screenshotted alongside a press got the
    /// resting screen and read it as "the animation never fired". The
    /// element is looked for for `look_for`, zero being one look.
    pub async fn long_press_capturing(
        &self,
        selector: &Selector,
        duration: Duration,
        look_for: Duration,
    ) -> Result<PressCapture, ExpectationFailure> {
        let udid = self.require_udid()?.to_string();
        self.ledger.record_tap(
            now_ms(),
            Some(format!(
                "longpress-capturing({}ms):{}",
                duration.as_millis(),
                describe_selector(selector)
            )),
        );
        let driver = self.driving()?;

        // The frames begin once the element is there: they are few, and
        // spent on the wait none would show the press. Not there, the press
        // looks once more and says so.
        let budget = smix_driver::poll::Budget::new(look_for);
        let _ = driver.wait_for(selector, look_for, None).await;
        let look_for = budget.left();

        // Capture past the press rather than racing its completion: a
        // frame taken after lift-up is labelled and costs one
        // screenshot, whereas cancelling a capture mid-flight leaves a
        // `simctl` child behind.
        let deadline_ms =
            smix_driver::host_now_ms() + duration.as_millis() as u64 + CAPTURE_OVERRUN_MS;
        let capturing = async {
            let mut frames = Vec::new();
            let mut stopped = None;
            while frames.len() < MAX_PRESS_FRAMES && smix_driver::host_now_ms() < deadline_ms {
                let start_ms = smix_driver::host_now_ms();
                match self.device.screenshot(&udid).await {
                    Ok(png) => frames.push((
                        smix_driver::CaptureSpan {
                            start_ms,
                            end_ms: smix_driver::host_now_ms(),
                        },
                        png,
                    )),
                    // One failing capture will fail identically for the
                    // rest of the window; stop rather than burn it.
                    Err(e) => {
                        stopped = Some(e.to_string());
                        break;
                    }
                }
            }
            (frames, stopped)
        };

        let (pressed, captured) = tokio::join!(
            driver.long_press_for(selector, duration, None, look_for),
            capturing
        );
        let timing = pressed?;
        let (captured, capture_stopped) = captured;
        Ok(PressCapture {
            timing,
            capture_stopped,
            frames: captured
                .into_iter()
                .map(|(span, png)| PressFrame {
                    placement: smix_driver::press_frame_placement(&timing, &span),
                    span,
                    png,
                })
                .collect(),
        })
    }
}

use crate::*;

impl App {
    // ---- act (driver-bound) -------------------------------------------

    /// Tap, then take one frame from the hand that tapped. One call rather
    /// than two: the thing photographed may not survive a round trip.
    pub async fn tap_then_capture(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(ActOutcome, CapturedAfterTap), ExpectationFailure> {
        tap_then_capture_with(self.driving()?, selector, look_for).await
    }

    /// Tap a selector, looked for for `look_for` (zero is one look), and
    /// report what the touch landed on: "a touch was synthesised" and "the
    /// element was tapped" are different claims, and a consumer once watched
    /// the first succeed ten times on a button whose counter never moved.
    /// The outcome lists every named element under the point, even when
    /// `Confirmed`. A target never found sent no touch: no ledger record.
    pub async fn tap(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<ActOutcome, ExpectationFailure> {
        let at = now_ms();
        let tapped = self.driving()?.tap_for(selector, None, look_for).await;
        if !matches!(&tapped, Err(e) if e.code.ends_a_look()) {
            self.ledger.record_tap(at, Some(format!("{selector:?}")));
        }
        tapped
    }

    /// Tap a selector `times` times in a row.
    ///
    /// One resolve and one request, with the touches spaced by
    /// `interval_ms` by the runner (on iOS no closer than one delivery,
    /// about 280 ms). `repeat` around `tapOn`
    /// sends each tap as its own request, which at ~400 ms per
    /// synthesise makes a rapid-tap gesture undriveable — and leaves
    /// the interval as whatever the round trip cost, so a flow cannot
    /// tell a slow harness from a broken app.
    ///
    /// `None` for either timing takes the runner's default. The target is
    /// looked for for `look_for`, zero being one look.
    pub async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.ledger
            .record_tap(now_ms(), Some(format!("{selector:?} x{times}")));
        self.driving()?
            .tap_burst(selector, times, interval_ms, hold_ms, None, look_for)
            .await
    }

    /// Tap a selector via an explicit dispatch mode. Use
    /// `TapMode::DaemonProxySynthesize` for RN Pressable buttons that
    /// don't fire `onPress` with the default `tap()` Apple-native-event
    /// -chain dispatch. All other selectors should use `tap(selector)`
    /// (no mode) — the default host-resolve plus `tap_at_norm_coord`
    /// path is faster and works for non-RN-Pressable elements. The target
    /// is looked for for `look_for`, zero being one look.
    pub async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: TapMode,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.ledger
            .record_tap(now_ms(), Some(format!("{selector:?}")));
        self.driving()?
            .tap_with_mode(selector, mode, None, look_for)
            .await
    }

    /// Put `text` in the field `selector` names.
    ///
    /// A named field is replaced: filling one twice leaves the second
    /// value, not both concatenated. It used to append, which reads as
    /// nothing at all in a secure field and surfaces as a login that
    /// fails with the right password typed.
    ///
    /// Typing into whatever holds focus — `fill(&focused(), …)`, the
    /// scalar `inputText:` verb, `pasteText` — still appends, because
    /// the rule is that you can only replace a field you named. That is
    /// also maestro's behaviour for those verbs, so a ported flow that
    /// types twice into one field still means what it meant.
    ///
    /// A named field is looked for for `look_for`, zero being one look; one
    /// that was not found had nothing typed: no ledger record. `focused` is
    /// not looked for, so the bound says nothing there.
    pub async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let at = now_ms();
        let names_a_field = !matches!(selector, Selector::Focused { .. });
        let out = match self.driving() {
            Ok(driver) => {
                driver
                    .fill_for(selector, text, None, names_a_field, look_for)
                    .await
            }
            Err(failure) => Err(failure),
        };
        if !names_a_field || !matches!(&out, Err(e) if e.code.ends_a_look()) {
            self.ledger.record_fill(at, Some(format!("{selector:?}")));
        }
        // A fill that named nothing and was refused has two ways out and
        // the driver's sentence mentions neither.
        match (out, names_a_field) {
            (Err(e), false) => Err(focused_fill_refusal(e)),
            (other, _) => other,
        }
    }

    /// Clear the field `selector` names, looked for for `look_for` (zero is
    /// one look), or the focused one, which is not looked for.
    pub async fn clear(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        self.driving()?.clear(selector, None, look_for).await
    }

    pub async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        self.driving()?.press_key(key).await
    }

    /// Scroll until `selector`'s target is reached, per `until` — see
    /// [`smix_driver::scroll_until`]. `direction` is which way to look for
    /// it: `Down` brings what is below into view.
    pub async fn scroll(
        &self,
        selector: &Selector,
        direction: SwipeDirection,
        until: &smix_driver::ScrollUntil,
    ) -> Result<(), ExpectationFailure> {
        smix_driver::scroll_until(self.driving()?, selector, direction, until).await
    }

    /// One swipe across the middle of the screen. `direction` is the way
    /// the finger travels — `Up` drags the content up, so what is below
    /// comes into view — as in a flow's `swipe: { direction }`. To name
    /// the content to look for instead, use [`Self::scroll_screen`].
    pub async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        let (from, to) = direction.finger_path();
        self.swipe_at_coord(from, to).await
    }

    pub async fn hide_keyboard(&self) -> Result<(), ExpectationFailure> {
        self.driving()?.hide_keyboard().await
    }

    pub async fn go_back(&self) -> Result<(), ExpectationFailure> {
        self.driving()?.back().await
    }

    /// Tap via `XCUIElement.tap()` over the XCTest gesture-recognizer
    /// chain instead of the default host-HID-at-coord path. The id
    /// selector is resolved runner-side via
    /// `XCUIApplication.descendants(matching: .any)
    /// .matching(identifier:).firstMatch.tap()`.
    ///
    /// **Why this exists**: SwiftUI `.sheet` / `.alert` /
    /// `.confirmationDialog` / `.fullScreenCover` dismiss buttons
    /// present in a separate modal window scene. The default
    /// `tap(&selector)` resolves the button frame and injects an IOKit
    /// event at that coord, but iOS routes the touch to the underlying
    /// scene's hit-target, so SwiftUI's onTap closure for the
    /// modal-window button never fires. `XCUIElement.tap()` operates on
    /// the resolved element handle and reaches the binding regardless
    /// of window topology.
    ///
    /// Use `tap(&selector)` for everything else — the default path is faster
    /// and works on non-modal SwiftUI / UIKit hierarchies.
    pub async fn tap_xcui(&self, id: &str) -> Result<(), ExpectationFailure> {
        self.ledger
            .record_tap(now_ms(), Some(format!("tap_xcui id={id}")));
        self.driving()?.tap_by_id(id).await
    }

    /// Apple Vision OCR find. Returns the matching text observation's
    /// bounding box (UIKit normalized) or `None`. `locales` are BCP-47
    /// language subtags; empty defaults to the SDK's current locale
    /// (`["en"]` if unset). Covers "lib without testID but with
    /// visible text" scenarios.
    ///
    /// Find a selector's centroid as viewport-normalized `(nx, ny)`.
    /// Returns `None` when the selector resolves no node / empty frame.
    /// An anchored point's anchor is not read here: it is read through
    /// `smix_driver::locate_for`.
    pub async fn find_norm_coord(
        &self,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure> {
        self.driving()?.find_norm_coord(selector).await
    }

    /// Eval JS against the app-side WKWebView bridge. Returns the JS
    /// result as a JSON Value. Bridge must be running in the target app.
    pub async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        self.driving()?.webview_eval(js).await
    }

    pub async fn find_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        let locales_slice = smix_driver::ocr_locales(locales);
        self.driving()?
            .find_text_by_ocr(text, &locales_slice, smix_driver::OCR_RECOGNITION_LEVEL)
            .await
    }

    /// Find by OCR + tap at frame center via IOHID synthesize.
    /// Convenience for the common OCR fallback path (OCR keyword → tap).
    /// The text is looked for for `look_for`, zero being one read of the
    /// screen; `ElementNotFound` when no read finds it.
    pub async fn tap_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let target = Selector::OcrText {
            ocr_text: text.to_string(),
            locales: locales.to_vec(),
            modifiers: Modifiers::default(),
        };
        let driver = self.driving()?;
        match smix_driver::locate_for(driver, &target, look_for).await {
            Ok((nx, ny)) => {
                self.ledger
                    .record_tap(now_ms(), Some(format!("tap_by_text_ocr text={text}")));
                driver.tap_at_norm_coord(nx, ny).await.map(|_| ())
            }
            Err(e) if e.code != FailureCode::ElementNotFound => Err(e),
            Err(_) => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("tap_by_text_ocr: OCR found no match for \"{text}\""),
                hint: Some(
                    "Apple Vision OCR returned 0 matching observations; check spelling \
                     / recognition language / surface contrast"
                        .into(),
                ),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })),
        }
    }

    /// Swipe between two normalized coordinate points — escape hatch for
    /// coord-based maestro yaml port (`swipe: { from: "X%,Y%", to: "X%,Y%" }`).
    /// Both points MUST be in [0, 1].
    ///
    /// **Escape hatch**: companion to [`Self::tap_at_coord`]. The
    /// Selector surface still forbids xpath/coord — this method is NOT
    /// a Selector, it is the direct wire entry. Only the `tap` and
    /// `swipe` coord forms exist; `fill_at_coord` / `anchor_at_coord` /
    /// `hover_at_coord` are intentionally NOT provided.
    pub async fn swipe_at_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        self.ledger.record_swipe_at_coord(now_ms(), from, to);
        self.driving()?.swipe_at_norm_coord(from, to).await
    }

    /// Two fingers moved apart (zoom in) or together (zoom out) about
    /// `pinch.centre`, optionally dragged before they lift.
    ///
    /// Checked here first, in the caller's terms; a finger that would
    /// leave this particular screen is the runner's refusal, which names
    /// the finger and the point.
    pub async fn pinch(&self, pinch: &smix_input::Pinch) -> Result<(), ExpectationFailure> {
        if let Err(why) = pinch.check() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("pinch: {why}"),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        }
        self.driving()?.pinch(pinch).await
    }

    /// A mouse pointer resting over a point or leaving the app. Mouse
    /// events, not touches: they reach a desktop window's hover styles,
    /// which a tap does not. iOS refuses by name.
    pub async fn mouse(&self, mouse: &smix_input::Mouse) -> Result<(), ExpectationFailure> {
        if let Err(why) = mouse.check() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("mouse: {why}"),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        }
        self.driving()?.mouse(mouse).await
    }

    /// Resize the desktop window of `app_id` (the app in front when
    /// `None`) to `size` and read it back: a window the app or the system
    /// keeps at another size is a failure naming both. Android only; iOS
    /// refuses by name.
    pub async fn set_window_size(
        &self,
        app_id: Option<&str>,
        size: smix_input::WindowSize,
    ) -> Result<(), ExpectationFailure> {
        if let Err(why) = size.check() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("setWindowSize: {why}"),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        }
        let got = self.driving()?.set_window_size(app_id, size).await?;
        size.read_back(got).map_err(|why| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::AssertionFailed),
                message: format!("setWindowSize: {why}"),
                ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
            })
        })
    }

    /// Press a key with modifiers held, such as `ctrl+s`. An iPhone or iPad
    /// simulator refuses it, naming the setting, with no keyboard connected.
    pub async fn press_key_combo(
        &self,
        combo: &smix_input::KeyCombo,
    ) -> Result<(), ExpectationFailure> {
        self.driving()?.press_key_combo(combo).await
    }

    /// Where the desktop window of `app_id` (the app in front when `None`)
    /// sits on its display, in px, its caption bar included. Android
    /// only; iOS refuses by name.
    pub async fn window_bounds(
        &self,
        app_id: Option<&str>,
    ) -> Result<smix_input::WindowBounds, ExpectationFailure> {
        self.driving()?.window_bounds(app_id).await
    }

    /// Swipe one gesture anchored at an element: the gesture starts from
    /// the selector's resolved centroid instead of the viewport centre.
    ///
    /// The anchor is looked for for `look_for`, zero being one look, then
    /// [`Self::swipe_at_coord`].
    /// [`Self::swipe_once`] and [`Self::scroll_screen`] always start at
    /// the viewport centre; this is how a caller says "drag this row".
    ///
    /// `direction` is the way the finger travels from the anchor, as in
    /// [`Self::swipe_once`]: `Left` drags the row toward the left edge.
    pub async fn swipe_from(
        &self,
        direction: SwipeDirection,
        from: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let start = smix_driver::locate_for(self.driving()?, from, look_for)
            .await
            .map_err(|mut e| {
                e.message = format!("swipe_from({direction}): {}", e.message);
                e.hint = Some(
                    "the anchor must be on screen and have a non-empty frame; \
                     use swipe_once() for a viewport-centred swipe"
                        .into(),
                );
                e
            })?;
        self.swipe_at_coord(start, direction.finger_end_from(start))
            .await
    }

    /// One step of a scroll with no selector: a flow's bare `scroll`.
    ///
    /// `direction` is which way to look for content: `Down` brings what
    /// is below into view, so on a touch screen the finger travels up —
    /// the opposite of [`Self::swipe_once`] for the same word — and an
    /// Apple TV presses the remote's down arrow. It is no swipe and goes
    /// out on its own route. [`Self::scroll`] scrolls until visible.
    pub async fn scroll_screen(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        let scroll = direction.screen_scroll();
        self.ledger
            .record_swipe_at_coord(now_ms(), scroll.from, scroll.to);
        self.driving()?.scroll_screen(&scroll).await
    }
}

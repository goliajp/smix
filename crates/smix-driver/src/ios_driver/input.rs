use crate::*;

mod field_first;

impl IosDriver {
    /// Rotate sim via swift `XCUIDevice.shared.orientation`. Routes to
    /// the runner-client `set_orientation` → POST /set-orientation.
    pub async fn set_orientation(
        &self,
        orientation: Orientation,
    ) -> Result<(), ExpectationFailure> {
        self.told(self.runner.set_orientation(orientation.as_wire()).await)
            .await?;
        Ok(())
    }

    /// Turn the device and say what the runner read of it: a turn the
    /// device reported otherwise is that read, not a failure.
    pub async fn turn(&self, orientation: Orientation) -> Result<TurnAnswer, ExpectationFailure> {
        self.told(self.runner.turn_answer(orientation.as_wire()).await)
            .await
    }

    /// Fill the named or focused field with the usual target lookup bound.
    pub async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<(), ExpectationFailure> {
        self.fill_for(selector, text, include, clear_first, TargetLook::usual())
            .await
    }

    /// Fill text into the focused / matched input.
    ///
    /// **paced fill**: the swift runner's daemon `_XCT_sendString`
    /// path bursts every keystroke at up to 200 chars/sec, which on
    /// real-sim outraces React Native's `onChangeText` debounce on
    /// the main thread — only the leading 2-3 keystrokes commit
    /// before later ones are dropped by the JS thread reconciler. The
    /// whole text goes in one request, which the runner types at
    /// [`smix_runner_client::FILL_PACE`] keystrokes a second.
    ///
    /// **where it types**: a named field is looked for in the tree the way
    /// a tap looks for its target, for `look_for` (zero is one look), a match that
    /// takes text before any other, then tapped for focus, then typed into
    /// through the `focused` form. A field the screen does not hold fails
    /// as not found, before anything is sent that could type. Only the
    /// form that names no field types where focus already is without
    /// looking; the key-events mode changes how the runner sends the
    /// characters, never where.
    pub async fn fill_for(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        if matches!(selector, Selector::Focused { .. }) {
            let focused = Selector::Focused {
                focused: True(true),
            };
            self.paced_fill_runner(&focused, text, include, clear_first)
                .await
        } else {
            self.tap_the_field(selector, include, look_for).await?;
            // The runner waits for some element to hold focus, not for
            // this one: with a keyboard already up for another field it
            // proceeds at its first look, and typing sent while focus is
            // still moving here would go into the field it is leaving.
            sleep(Duration::from_millis(300)).await;
            let focused = Selector::Focused {
                focused: True(true),
            };
            let Err(e) = self
                .paced_fill_sent(&focused, text, include, clear_first)
                .await
            else {
                return Ok(());
            };
            let Some(saw) = super::focus_not_taken::runner_saw(&e) else {
                return Err(self.failed(e).await);
            };
            let now = self.tree(include).await.ok();
            Err(super::focus_not_taken::failure(
                selector,
                &saw,
                now.as_ref(),
            ))
        }
    }

    /// Post the whole text in one request, typed at [`FILL_PACE`]
    /// keystrokes a second.
    ///
    /// The pace is for React Native: the daemon types at up to 200 a
    /// second, and a field typed that fast commits its first two or three
    /// keys and drops the rest while its JS thread catches up. This used
    /// to be one request per character with a 50 ms pause between them,
    /// which paced it as well and cost a round trip per character — about
    /// 0.33 s each on a consumer's simulator.
    ///
    /// [`FILL_PACE`]: smix_runner_client::FILL_PACE
    async fn paced_fill_runner(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<(), ExpectationFailure> {
        let sent = self
            .paced_fill_sent(selector, text, include, clear_first)
            .await;
        self.told(sent).await
    }

    /// [`Self::paced_fill_runner`], with the runner's own answer.
    async fn paced_fill_sent(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<(), smix_runner_client::RunnerTransportError> {
        // Nothing to type, but "fill it with nothing" is a request to
        // empty the field, and dropping it would leave the old value in
        // place.
        if text.is_empty() && !clear_first {
            return Ok(());
        }
        self.runner
            .fill_paced(
                selector,
                text,
                include,
                clear_first,
                smix_runner_client::FILL_PACE,
            )
            .await
            .map(|_| ())
    }

    /// Clear the focused input, or look for and tap the named field first.
    pub async fn clear(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        if !matches!(selector, Selector::Focused { .. }) {
            self.tap_the_field(selector, include, look_for).await?;
            sleep(Duration::from_millis(300)).await;
        }
        let focused = Selector::Focused {
            focused: True(true),
        };
        self.told(self.runner.clear(&focused, include).await)
            .await
            .map(|_| ())
    }

    /// Tap the field `selector` names for focus, a match that takes text
    /// before any other, looked for for `look_for`.
    async fn tap_the_field(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let Some(tapped) = field_first::field_first(selector) else {
            return self.tap_for(selector, include, look_for).await.map(|_| ());
        };
        self.tap_for(&tapped, include, look_for)
            .await
            .map(|_| ())
            .map_err(|e| field_first::said_of(e, &tapped, selector))
    }

    /// Press a named key, sent where the device's keyboard state says.
    pub async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        self.press_routed(&crate::key_route::KeyAsked::Key(key))
            .await
    }

    /// `POST /swipe-once` passthru.
    pub async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        self.told(self.runner.swipe_once(direction).await).await?;
        Ok(())
    }

    /// `POST /hide-keyboard`; how the runner put the keyboard away.
    pub async fn hide_keyboard(&self) -> Result<Option<String>, ExpectationFailure> {
        self.told(self.runner.hide_keyboard().await).await
    }

    /// Whether a target the tree marks as covered can be touched anyway.
    ///
    /// The tree's mark is geometry — something drawn later lies over the
    /// target's centre — which is right for a sheet and wrong for a layer
    /// that lets touches through. With an identifier to ask about, the
    /// runner hit-tests the element itself and that answer decides; without
    /// one, or without an answer, the mark stands.
    pub(crate) async fn reachable_after_all(&self, n: &smix_screen::A11yNode) -> bool {
        let Some(id) = n.identifier.as_deref().filter(|s| !s.is_empty()) else {
            return false;
        };
        matches!(self.runner.element_hittable(id).await, Ok(Some(true)))
    }

    /// `POST /back` passthru.
    pub async fn back(&self) -> Result<(), ExpectationFailure> {
        self.back_saying().await.map(|_| ())
    }

    /// Back, and which of the runner's readings decided the screen had
    /// moved. `noIdentity` is the runner having waited without looking.
    pub async fn back_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        self.told(self.runner.back_settled().await).await
    }

    /// `POST /tap-by-id {id}` passthru — `XCUIElement.tap()` via the
    /// XCTest gesture-recognizer chain. SwiftUI `.sheet` / `.alert` /
    /// `.confirmationDialog` / `.fullScreenCover` dismiss buttons need
    /// this path because the default host-HID-at-coord injects an
    /// IOKit-level touch that doesn't fire the modal's SwiftUI binding
    /// closure. Returns `ElementNotFound` when the runner reports
    /// `ok=false`.
    pub async fn tap_by_id(&self, id: &str) -> Result<(), ExpectationFailure> {
        let ok = self.told(self.runner.tap_by_id(id).await).await?;
        if !ok {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("tap_by_id: element not found — id=\"{id}\""),
                hint: Some(
                    "runner XCUIQuery returned no match; check id spelling or wait for screen to settle"
                        .into(),
                ),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            }));
        }
        Ok(())
    }

    /// Eval JS via the app-side WKWebView bridge. Direct HTTP POST to
    /// `127.0.0.1:28080/eval` (iOS sim shares host loopback) — does
    /// NOT use the XCUITest runner. Returns the parsed JS result as a
    /// JSON Value; surfaces bridge error / transport failure as
    /// DriverError.
    pub async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        self.runner.webview_eval(js).await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("webview_eval: {e}"),
                no_runner_answered: crate::no_runner_answered(&e),
                ..FailureInit::caused_by(crate::transport_cause(&e))
            })
        })
    }

    /// `POST /find-text-by-ocr` passthru — Apple Vision OCR over the
    /// current XCUIScreen screenshot. Returns the matching text
    /// observation's bounding box (UIKit normalized) or `None`.
    pub async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        self.told(
            self.runner
                .find_text_by_ocr(text, locales, recognition_level)
                .await,
        )
        .await
    }

    /// `POST /swipe-at-norm-coord {from, to}` passthru — escape hatch
    /// from-to swipe gesture sibling to [`Self::tap_at_norm_coord`].
    /// `from` / `to` are normalized to viewport `(0, 1)`. Escape-hatch
    /// companion to `tap_at_coord`.
    pub async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), ExpectationFailure> {
        let Err(e) = self.runner.swipe_at_norm_coord(from, to).await else {
            return Ok(());
        };
        Err(self
            .failed_as(e, |e| crate::tv_swipe::swipe_failure(e, from, to))
            .await)
    }

    /// `POST /pinch-at-norm-coord` passthru — two fingers in one gesture.
    pub async fn pinch(&self, pinch: &Pinch) -> Result<(), ExpectationFailure> {
        self.told(self.runner.pinch_at_norm_coord(pinch).await)
            .await
    }

    /// `POST /foreground {bundleId}` passthru.
    pub async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        self.told(self.runner.foreground(bundle_id).await).await?;
        Ok(())
    }
}

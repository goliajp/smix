use super::*;

impl AndroidDriver {
    pub(super) async fn tap_inner(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        // Host-resolve + tap_at_norm_coord (mirrors IosDriver Path B),
        // judged by what the runner says the touch was delivered to —
        // the same judgement the iOS tap gets.
        let (aimed, landed) = crate::touch_aimed::touch_where_aimed(
            selector,
            look_for,
            |left| resolve_aimed(self, selector, include, left, true),
            |nx, ny, reader, target| async move {
                self.runner
                    .tap_at_norm_coord_aimed_at(
                        nx,
                        ny,
                        1,
                        None,
                        None,
                        Some(reader),
                        target.as_ref(),
                    )
                    .await
            },
            |e| self.failed("tap: runner.tap_at_norm_coord", e),
        )
        .await?;
        self.landed(selector, aimed, &landed).await
    }

    pub(super) async fn tap_burst_inner(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let (aimed, landed) = crate::touch_aimed::touch_where_aimed(
            selector,
            look_for,
            |left| resolve_aimed(self, selector, include, left, true),
            |nx, ny, reader, target| async move {
                self.runner
                    .tap_at_norm_coord_aimed_at(
                        nx,
                        ny,
                        times.max(1),
                        interval_ms,
                        hold_ms,
                        Some(reader),
                        target.as_ref(),
                    )
                    .await
            },
            |e| self.failed("tap_burst: runner.tap_at_norm_coord", e),
        )
        .await?;
        self.landed(selector, aimed, &landed).await.map(|_| ())
    }

    pub(super) async fn double_tap_inner(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        // Host-resolve + /double-tap-at-norm-coord (Kotlin
        // side dispatches 2 clicks 150ms apart), judged like a tap. The
        // trait has no outcome to return here, so a miss is the error.
        let aim = resolve_aimed(self, selector, include, look_for, false).await?;
        let sent = crate::phases::time(
            "touch",
            self.runner
                .double_tap_at_norm_coord_aimed(aim.0, aim.1, Some(aim.3)),
        )
        .await;
        let landed = self.told("double_tap", sent).await?;
        self.landed(selector, aim, &landed).await.map(drop)
    }

    /// A long press with the usual target lookup bound and its hit verdict.
    pub async fn long_press_judged(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<(crate::PressTiming, crate::ActVerdict), ExpectationFailure> {
        self.long_press_judged_for(selector, duration, include, crate::TargetLook::usual())
            .await
    }

    /// A long press on a target looked for for `look_for`, with what the
    /// hit check said of it.
    pub(crate) async fn long_press_judged_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(crate::PressTiming, crate::ActVerdict), ExpectationFailure> {
        // Host-resolve + /long-press-at-norm-coord with the duration: the
        // runner puts the finger down, waits, and lifts it.
        let aim = resolve_aimed(self, selector, include, look_for, false).await?;
        let duration_ms = duration.as_millis() as u64;
        // The runner reports nothing about when the touch was down, so
        // the bounds are unavailable rather than guessed —
        // `captureDuring` refuses on Android instead of handing back a
        // frame it cannot place. Where it was delivered is known, and
        // judged like a tap.
        let sent = crate::phases::time(
            "touch",
            self.runner
                .long_press_at_norm_coord_aimed(aim.0, aim.1, duration_ms, Some(aim.3)),
        )
        .await;
        let landed = self.told("long_press", sent).await?;
        let landing = self.landed(selector, aim, &landed).await;
        landing.map(|landed| (crate::PressTiming::unplaceable(), landed.verdict))
    }

    /// Back, and which of the runner's readings decided the screen had
    /// moved; `None` from a runner that does not say.
    pub async fn back_saying(&self) -> Result<Option<String>, ExpectationFailure> {
        // Kotlin /back injects KEYCODE_BACK and reads whether the screen
        // moved. Its refusal keeps its branch, as it does on iOS.
        match self.runner.back_settled().await {
            Ok(settled_by) => Ok(settled_by),
            Err(e) => {
                let named = |e| {
                    let mut f = crate::transport_to_failure(e);
                    f.message = format!("AndroidDriver::back: {}", f.message);
                    f
                };
                Err(self.failed_as(e, named).await)
            }
        }
    }

    /// [`Driver::set_window_size`], and whether the runner, which compares
    /// in pixels, found the window at the size it set, and what it read at
    /// the look before the last.
    pub async fn set_window_size_judged(
        &self,
        app: Option<&str>,
        size: WindowSize,
    ) -> Result<smix_runner_client::Resized, ExpectationFailure> {
        let set = self.runner.window_size_judged(app, size).await;
        self.told(&format!("set_window_size {size}"), set).await
    }
}

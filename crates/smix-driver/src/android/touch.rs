use super::*;

impl AndroidDriver {
    pub(super) async fn tap_inner(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<crate::ActOutcome, ExpectationFailure> {
        // Host-resolve + tap_at_norm_coord (mirrors IosDriver Path B),
        // judged by what the runner says the touch was delivered to —
        // the same judgement the iOS tap gets.
        let (aimed, landed) = crate::touch_aimed::touch_where_aimed(
            selector,
            || resolve_aimed(self, selector, include),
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
    ) -> Result<(), ExpectationFailure> {
        let (aimed, landed) = crate::touch_aimed::touch_where_aimed(
            selector,
            || resolve_aimed(self, selector, include),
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

    pub(super) async fn long_press_inner(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<crate::PressTiming, ExpectationFailure> {
        let pressed = self.long_press_judged(selector, duration, include).await;
        pressed.map(|(timing, _)| timing)
    }

    /// A long press, with what the hit check said of it.
    pub async fn long_press_judged(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<(crate::PressTiming, crate::ActVerdict), ExpectationFailure> {
        // Host-resolve + /long-press-at-norm-coord with the duration: the
        // runner puts the finger down, waits, and lifts it.
        let aim = resolve_aimed(self, selector, include).await?;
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
}

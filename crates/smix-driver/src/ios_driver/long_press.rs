use crate::*;

impl IosDriver {
    /// Long-press a selector with the usual target lookup bound.
    pub async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<PressTiming, ExpectationFailure> {
        self.long_press_for(selector, duration, include, TargetLook::usual())
            .await
    }

    /// Long-press a selector for `duration`: one touch held that long on
    /// the tap route, judged like a tap. Same as Maestro `longPressOn`.
    /// The target is looked for for `look_for`; zero is one look.
    ///
    /// Returns when the touch was held, anchored to this host's clock,
    /// so a caller capturing frames alongside can tell whether they
    /// fall inside the press. See [`press_frame_placement`]. A runner
    /// that does not report the bounds gets [`PressTiming::unplaceable`].
    pub async fn long_press_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<PressTiming, ExpectationFailure> {
        self.long_press_judged_for(selector, duration, include, look_for)
            .await
            .map(|(timing, _)| timing)
    }

    /// A long press with the usual target lookup bound and its hit verdict.
    pub async fn long_press_judged(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<(PressTiming, ActVerdict), ExpectationFailure> {
        self.long_press_judged_for(selector, duration, include, crate::TargetLook::usual())
            .await
    }

    /// [`Self::long_press_for`], with what the hit check said of the press.
    pub(crate) async fn long_press_judged_for(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(PressTiming, ActVerdict), ExpectationFailure> {
        let aim = self
            .resolve_aimed(selector, include, look_for, None, false)
            .await?;
        let hold_ms = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
        let sent_ms = host_now_ms();
        let landed = phases::time(
            "touch",
            self.runner
                .tap_at_norm_coord_aimed(aim.0, aim.1, 1, None, Some(hold_ms), Some(aim.3)),
        )
        .await;
        let landed = self.told(landed).await?;
        let received_ms = host_now_ms();
        let verdict = self.landed(selector, aim, &landed).await?.verdict;
        let timing = match landed.press() {
            Some(p) => PressTiming {
                sent_ms,
                received_ms,
                latest_down_offset_ms: p.latest_down_offset_ms,
                earliest_up_offset_ms: p.earliest_up_offset_ms,
                handler_wall_ms: p.handler_wall_ms,
            },
            None => PressTiming::unplaceable(),
        };
        Ok((timing, verdict))
    }
}

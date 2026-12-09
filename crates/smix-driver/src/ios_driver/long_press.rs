use crate::*;

impl IosDriver {
    /// Long-press a selector for `duration`: one touch held that long on
    /// the tap route, judged like a tap. Same as Maestro `longPressOn`.
    ///
    /// Returns when the touch was held, anchored to this host's clock,
    /// so a caller capturing frames alongside can tell whether they
    /// fall inside the press. See [`press_frame_placement`]. A runner
    /// that does not report the bounds gets [`PressTiming::unplaceable`].
    pub async fn long_press(
        &self,
        selector: &Selector,
        duration: Duration,
        include: Option<IncludeScope>,
    ) -> Result<PressTiming, ExpectationFailure> {
        let pressed = self.long_press_judged(selector, duration, include).await;
        pressed.map(|(timing, _)| timing)
    }
}

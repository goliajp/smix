use crate::*;
use smix_selector_resolver::failure::WhyUntouched;

impl IosDriver {
    /// Tap a selector via an explicit dispatch mode. Used to opt into
    /// the runner-side `daemonProxySynthesize` path for RN Pressable
    /// buttons whose `RCTTouchHandler` gesture recognizer does not fire
    /// `onPress` when the host-side `tap_at_norm_coord` Apple native
    /// event chain is used.
    ///
    /// `TapMode::DaemonProxySynthesize` routes through `POST /tap`
    /// (runner resolves selector + synthesizes via
    /// `XCTRunnerDaemonSession.daemonProxy
    /// ._XCT_synthesizeEvent:completion:`). The existing
    /// [`SimctlDriver::tap`] method keeps the host-resolve +
    /// `tap_at_norm_coord` default for callers that don't need the
    /// daemonProxy alternative.
    pub async fn tap_with_mode(
        &self,
        selector: &Selector,
        mode: TapMode,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        require_runner_resolvable_selector(selector, "/tap")?;
        // the runner answers 404 not_found until the target is on screen, so
        // this loop is the tap's look for its target; each call is told what
        // is left of the bound and looks that long by the same rule
        let budget = poll::Budget::new(look_for);
        loop {
            let look = budget.look();
            let e = match self
                .runner
                .tap_within(selector, mode, include, budget.left())
                .await
            {
                Ok(_result) => return Ok(()),
                Err(e) => e,
            };
            // only a runner that says it sent no touch is asked again: it
            // found nothing (404), or could not look (503). After any other
            // failure the touch may have gone in, or nothing would change
            let unread = matches!(&e, RunnerTransportError::NonSuccessStatus { status: 503, body, .. }
                if body.contains("\"look_failed\""));
            let untouched = unread
                || (crate::absent_route::route(&e).is_none()
                    && matches!(
                        &e,
                        RunnerTransportError::NonSuccessStatus { status: 404, .. }
                    ));
            if !untouched || budget.spent_by(look) {
                let mut failure = self.failed(e).await;
                if unread {
                    failure.unread_looks = Some(1);
                }
                return Err(match failure.code {
                    FailureCode::ElementNotFound => failure.sent_no_touch(WhyUntouched::NotThere),
                    _ => failure,
                });
            }
            sleep(budget.pause_within()).await;
        }
    }
}

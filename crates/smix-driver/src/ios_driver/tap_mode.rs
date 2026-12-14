use crate::*;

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
        let start = Instant::now();
        // the runner answers 404 not_found until the target is on screen, so
        // this loop is the tap's look for its target
        let timeout = look_for;

        loop {
            match self.runner.tap(selector, mode, include).await {
                Ok(_result) => return Ok(()),
                Err(e) => {
                    // a 4xx refuses the request's shape and a runner without
                    // the route has none: neither answers otherwise next time
                    let permanent = crate::absent_route::route(&e).is_some()
                        || matches!(
                            &e,
                            RunnerTransportError::NonSuccessStatus { status, .. }
                                if (400..500).contains(status) && *status != 404
                        );
                    if permanent || start.elapsed() > timeout {
                        return Err(self.failed(e).await);
                    }
                    sleep(poll::pause_after(start.elapsed())).await;
                    continue;
                }
            }
        }
    }
}

use crate::*;

impl IosDriver {
    // ---- act -----------------------------------------------------------

    /// Tap a selector. Host-side resolve → centroid →
    /// `runner.tap_at_norm_coord` (Apple native event chain), with a
    /// 5s implicit wait + retry loop.
    ///
    /// The resolve+centroid+normalize pipeline lives in the
    /// [`smix_host_coord_resolver`] stone; this method orchestrates the
    /// smix-specific 5s implicit-wait loop plus AI-readable failure
    /// rendering + runner injection.
    /// Tap a selector, and report what the touch landed on.
    ///
    /// Returns an outcome rather than unit: "the touch was synthesised"
    /// and "the element was tapped" are different claims, and this used
    /// to make the first while callers read the second.
    pub async fn tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<ActOutcome, ExpectationFailure> {
        let (aimed, landed) = touch_aimed::touch_where_aimed(
            selector,
            || self.resolve_aimed(selector, include),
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
            |e| self.failed(e),
        )
        .await?;
        self.landed(selector, aimed, &landed).await
    }

    /// Where a touch aimed at `selector` goes, and the node it is aimed
    /// at — the half of a tap that double-tap and long-press share, so
    /// all three are delivered by one route and judged by one
    /// [`landing_outcome`].
    async fn resolve_aimed(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Aimed, ExpectationFailure> {
        let budget = poll::Budget::new(Duration::from_millis(TOTAL_TIMEOUT_MS));
        let began = std::time::Instant::now();

        // Before aiming: if the point this is about to compute will be read
        // in a different space than it is computed in, the touch cannot
        // land where the tree says the element is. Asked after the first
        // reading of the tree, whose answer says whether the runner checks
        // this itself before the touch.
        let mut spaces_checked = false;
        loop {
            // Transport retry parity with wait_for / find. Tree fetch
            // transient transport drops (runner socket refusal /
            // concurrent-handling hiccup) are re-tried in-loop.
            let look = budget.look();
            let perceived = self.perceived_with_retry(include).await?;
            if !spaces_checked {
                self.refuse_if_spaces_disagree().await?;
                spaces_checked = true;
            }
            let read_by = std::sync::Mutex::new(perceived.source);
            let tree = perceived.root;
            match resolve_to_norm_coord(&tree, selector) {
                // The matched node is kept, not just its centre: the
                // runner reports what the tapped point turned out to be
                // inside, and that is only worth anything next to what
                // was aimed at.
                Ok(_) => {
                    let node = resolve_selector(&tree, selector);
                    // Found, and out of reach. A modal leaves what is behind
                    // it in the tree and swallows touches aimed there, so
                    // this tap would be dispatched, land on nothing, and
                    // report success — which is what it did until now.
                    //
                    // Only an explicit no refuses. A runner that does not
                    // fill the field says nothing, and treating silence as
                    // a refusal would take tapping away from everyone who
                    // has not upgraded.
                    //
                    // A cover on its way out is waited for, as a target on its
                    // way in is: a sheet confirmed one step earlier is still
                    // sliding away, and refusing at the first look failed the
                    // tap after it within 150 ms over a live picture.
                    if let Some(n) = node
                        && let TouchVerdict::Refuse(why) =
                            smix_runner_client::touch_verdict(n.hittable)
                        && !self.reachable_after_all(n).await
                    {
                        if !budget.spent_by(look) {
                            sleep(poll::pause_after(began.elapsed())).await;
                            continue;
                        }
                        return Err(ExpectationFailure::new(
                            FailureInit {
                                code: Some(FailureCode::NotVisible),
                                message: format!("{}: {why}", describe_selector(selector)),
                                selector: Some(selector.clone()),
                                ..Default::default()
                            }
                            .with_screen(screen_facts(&tree, 10)),
                        ));
                    }
                    // Where a touch reaches it, which is not its centre when
                    // the keyboard or the status bar is over that. Read by
                    // the same rule as every re-reading below: a target that
                    // shows nowhere is not on screen yet, and its centre is
                    // not a place to touch.
                    let Some(first) = aim_in(&tree, selector, RunnerFrame::Whole)? else {
                        if budget.spent_by(look) {
                            return Err(element_not_found(&tree, selector));
                        }
                        sleep(poll::pause_after(began.elapsed())).await;
                        continue;
                    };
                    phases::mark("find", began);
                    // Aimed only at a target that has stopped moving: this
                    // tree may be a frame of an entrance still under way.
                    // iOS frames are in points.
                    let wait = settle::with_runner_check(
                        self.settle,
                        &first,
                        self.runner.aim_checks().frame(),
                    );
                    let (nx, ny, aimed) = phases::time(
                        "settle",
                        settle::until_settled(
                            first,
                            || async {
                                let t = self.perceived_with_retry(include).await?;
                                *read_by.lock().expect("never poisoned") = t.source;
                                settle_reading(&t.root, selector, RunnerFrame::Whole)
                            },
                            1.0,
                            settle::POLL,
                            wait,
                        ),
                    )
                    .await?;
                    return Ok((
                        nx,
                        ny,
                        aimed,
                        verdict_reader(*read_by.lock().expect("never poisoned")),
                    ));
                }
                Err(HostResolveError::NotFound) => {
                    if budget.spent_by(look) {
                        return Err(element_not_found(&tree, selector));
                    }
                    sleep(poll::pause_after(began.elapsed())).await;
                    continue;
                }
                Err(HostResolveError::EmptyMatchedFrame) => {
                    return Err(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::ElementNotFound),
                        message: format!(
                            "matched node has empty/offscreen frame: {}",
                            describe_selector(selector)
                        ),
                        selector: Some(selector.clone()),
                        hint: Some(
                            "node bounds w*h == 0; element may be offscreen or hidden".into(),
                        ),
                        ..Default::default()
                    }));
                }
                Err(HostResolveError::UnknownAppFrame) => {
                    return Err(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!(
                            "tree bounds w/h ≤ 0 — unknown app frame: {}",
                            describe_selector(selector)
                        ),
                        selector: Some(selector.clone()),
                        hint: Some(
                            "runner returned a tree with empty app frame; app may not be foregrounded"
                                .into(),
                        ),
                        ..Default::default()
                    }));
                }
                Err(HostResolveError::CentroidOutOfFrame { nx, ny }) => {
                    return Err(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::ElementNotFound),
                        message: format!(
                            "matched node centroid out of app frame: {}",
                            describe_selector(selector)
                        ),
                        selector: Some(selector.clone()),
                        hint: Some(format!(
                            "centroid (nx={:.3}, ny={:.3}) outside (0,1); element offscreen",
                            nx, ny
                        )),
                        ..Default::default()
                    }));
                }
            }
        }
    }

    /// Tap a selector several times in a row.
    ///
    /// Found once — read and held still, as a tap is — then handed to the
    /// runner in one request carrying `times` touches spaced by
    /// `interval_ms`. The spacing is the number given, not the round trip:
    /// ten separate taps cost ten ~400 ms requests, and a gesture gated on
    /// a 500 ms window sat right on that boundary. The iOS runner cannot
    /// start a touch before the last was delivered, about 280 ms.
    ///
    /// The runner reads what is under the point just before the first
    /// touch, so that touch is judged as a tap is; after it the screen may
    /// change, so the later ones are not. Android does the same.
    pub async fn tap_burst(
        &self,
        selector: &Selector,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        let (aimed, landed) = touch_aimed::touch_where_aimed(
            selector,
            || self.resolve_aimed(selector, include),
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
            |e| self.failed(e),
        )
        .await?;
        self.landed(selector, aimed, &landed).await.map(|_| ())
    }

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
    ) -> Result<(), ExpectationFailure> {
        require_runner_resolvable_selector(selector, "/tap")?;
        let start = Instant::now();
        let timeout = Duration::from_millis(TOTAL_TIMEOUT_MS);

        loop {
            match self.runner.tap(selector, mode, include).await {
                Ok(_result) => return Ok(()),
                Err(e) => {
                    // 4xx is the runner refusing the request shape — it
                    // will refuse it identically on every retry, so the
                    // 5s budget bought nothing but latency.
                    let permanent = matches!(
                        &e,
                        smix_runner_client::RunnerTransportError::NonSuccessStatus {
                            status, ..
                        } if (400..500).contains(status) && *status != 404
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

    /// Double-tap a selector: two touches in one synthesise on the tap
    /// route, judged like a tap. Same as Maestro `doubleTapOn`. A burst
    /// of two separate taps would arrive too far apart to be one gesture.
    ///
    /// It went to `/double-tap`, an XCUI element action that answered
    /// `ok` and nothing about where the touch went, and by its own note
    /// did not fire on a React Native modal.
    pub async fn double_tap(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<(), ExpectationFailure> {
        let aim = self.resolve_aimed(selector, include).await?;
        let landed = phases::time(
            "touch",
            self.runner
                .double_tap_gesture_aimed(aim.0, aim.1, Some(aim.3)),
        )
        .await;
        let landed = self.told(landed).await?;
        self.landed(selector, aim, &landed).await.map(drop)
    }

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
        let aim = self.resolve_aimed(selector, include).await?;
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
        self.landed(selector, aim, &landed).await?;
        Ok(match landed.press() {
            Some(p) => PressTiming {
                sent_ms,
                received_ms,
                latest_down_offset_ms: p.latest_down_offset_ms,
                earliest_up_offset_ms: p.earliest_up_offset_ms,
                handler_wall_ms: p.handler_wall_ms,
            },
            None => PressTiming::unplaceable(),
        })
    }
}

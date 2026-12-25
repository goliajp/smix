use std::sync::Mutex;

use crate::container_inputs::ContainerInputs;
use crate::shared_name::Count;
use crate::*;
use smix_runner_wire::typed::Tapped;
use smix_selector_resolver::failure::WhyUntouched;

/// What the reading an aim comes from says of the node aimed at.
pub(crate) struct NamedAs {
    /// who else goes by its name
    pub(crate) count: Count,
    pub(crate) inputs: ContainerInputs,
}

impl NamedAs {
    const NOT_READ: Self = Self {
        count: Count::NONE,
        inputs: ContainerInputs::NONE,
    };
}

impl IosDriver {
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
        self.tap_for(selector, include, TargetLook::usual()).await
    }

    /// [`Self::tap`], looking for the target for `look_for`; zero is one
    /// look.
    pub async fn tap_for(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<ActOutcome, ExpectationFailure> {
        let (outcome, _, _) = self.tap_at_aim(selector, include, look_for).await?;
        crate::landing::warn_of_a_miss(&outcome, str::to_owned);
        Ok(outcome)
    }

    /// [`Self::tap_for`], with the normalised point the touch was sent to
    /// and who else goes by what names the target. Warning
    /// of a miss that was let through is the caller's.
    pub(crate) async fn tap_at_aim(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<(ActOutcome, [f64; 2], NamedAs), ExpectationFailure> {
        let named = Mutex::new(NamedAs::NOT_READ);
        let (aimed, landed) = touch_aimed::touch_where_aimed(
            selector,
            look_for,
            |left| self.resolve_aimed(selector, include, left, Some(&named), true),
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
        let point = [aimed.0, aimed.1];
        let named = named.into_inner().expect("never poisoned");
        let outcome = self.judged(selector, aimed, &landed).await?;
        Ok((outcome, point, named))
    }

    /// Where a touch aimed at `selector` goes, and the node it is aimed
    /// at — the half of a tap that double-tap and long-press share, so
    /// all three are delivered by one route and judged by one
    /// [`landing_outcome`]. `named`, when given, is set by the reading the
    /// aim comes from: who goes by the node's name. `runner_checks` says the
    /// touch will be sent with its target, so the runner makes the last of
    /// the readings that must agree; without it the host makes them all.
    pub(super) async fn resolve_aimed(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
        named: Option<&Mutex<NamedAs>>,
        runner_checks: bool,
    ) -> Result<Aimed, ExpectationFailure> {
        let budget = poll::Budget::new(look_for);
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
                                ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
                            }
                            .with_screen(screen_facts(&tree, 10)),
                        )
                        .sent_no_touch(
                            out_of_reach::of_node(&tree, n)
                                .unwrap_or_else(|| WhyUntouched::Covered.into()),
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
                    note_named(named, &tree, selector);
                    phases::mark("find", began);
                    // Aimed only at a target that has stopped moving: this
                    // tree may be a frame of an entrance still under way.
                    // iOS frames are in points.
                    let wait = settle::with_runner_check(
                        self.settle,
                        runner_checks && self.runner.aim_checks().frame(),
                    );
                    let (nx, ny, aimed) = phases::time(
                        "settle",
                        settle::until_settled(
                            first,
                            || async {
                                let t = self.perceived_with_retry(include).await?;
                                *read_by.lock().expect("never poisoned") = t.source;
                                note_named(named, &t.root, selector);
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
                Err(e) => return Err(unplaced(selector, &e)),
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
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let (aimed, landed) = touch_aimed::touch_where_aimed(
            selector,
            look_for,
            |left| self.resolve_aimed(selector, include, left, None, true),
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
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let aim = self
            .resolve_aimed(selector, include, look_for, None, false)
            .await?;
        let landed = phases::time(
            "touch",
            self.runner
                .double_tap_gesture_aimed(aim.0, aim.1, Some(aim.3)),
        )
        .await;
        let landed = self.told(landed).await?;
        self.landed(selector, aim, &landed).await.map(drop)
    }
}

fn note_named(named: Option<&Mutex<NamedAs>>, tree: &A11yNode, selector: &Selector) {
    let Some(named) = named else {
        return;
    };
    let read = resolve_selector(tree, selector).map_or(NamedAs::NOT_READ, |node| {
        let name = |s: &Option<String>| s.clone().unwrap_or_default();
        let name = Tapped::of(&name(&node.identifier), &name(&node.label), None);
        NamedAs {
            count: Count::of(tree, node, name.as_ref()),
            inputs: ContainerInputs::of(tree, node),
        }
    });
    *named.lock().expect("never poisoned") = read;
}

/// The failure for an element the tree holds at no place a touch can go.
fn unplaced(selector: &Selector, e: &HostResolveError) -> ExpectationFailure {
    let said = describe_selector(selector);
    let (code, message, hint, cause) = match e {
        HostResolveError::UnknownAppFrame => (
            FailureCode::DriverError,
            format!("tree bounds w/h ≤ 0 — unknown app frame: {said}"),
            "runner returned a tree with empty app frame; app may not be foregrounded".to_string(),
            smix_error::Cause::Unknown,
        ),
        HostResolveError::CentroidOutOfFrame { nx, ny } => (
            FailureCode::ElementNotFound,
            format!("matched node centroid out of app frame: {said}"),
            format!("centroid (nx={nx:.3}, ny={ny:.3}) outside (0,1); element offscreen"),
            FailureCode::ElementNotFound.usual_cause(),
        ),
        HostResolveError::EmptyMatchedFrame | HostResolveError::NotFound => (
            FailureCode::ElementNotFound,
            format!("matched node has empty/offscreen frame: {said}"),
            "node bounds w*h == 0; element may be offscreen or hidden".to_string(),
            FailureCode::ElementNotFound.usual_cause(),
        ),
    };
    let failure = ExpectationFailure::new(FailureInit {
        code: Some(code),
        message,
        selector: Some(selector.clone()),
        hint: Some(hint),
        ..FailureInit::caused_by(cause)
    });
    out_of_reach::unplaced(failure, e)
}

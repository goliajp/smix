use crate::absent_route::Refused;
use crate::*;

impl IosDriver {
    // ---- wait ----------------------------------------------------------

    /// Poll until the selector resolves to a node, or timeout fires.
    /// Returns the matched node (cloned). The usual bound
    /// ([`crate::TargetLook::usual`]) by default; looks are
    /// paced by [`poll::pause_after`].
    pub async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        let start = Instant::now();
        let budget = poll::Budget::new(timeout);
        // A transport error (a sim still launching answers /tree with
        // snapshot_unavailable) is waited out like a miss, and only the last
        // one is surfaced; an app that stays out of front ends it sooner.
        // A pattern that does not compile fails at once, not at the timeout,
        // and so does a runner answering that it has no such route.
        let Some(ctx) = ResolverContext::new(selector) else {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::Timeout),
                message: format!(
                    "waitFor({}): selector pattern failed to compile",
                    describe_selector(selector)
                ),
                selector: Some(selector.clone()),
                hint: Some(
                    "regex Pattern compile error — check selector syntax (unbalanced bracket / invalid escape / etc.)"
                        .into(),
                ),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        };
        let mut last_transport_err: Option<ExpectationFailure> = None;
        // Tracks "the tree matched but the live on-screen
        // check refuted it" across poll iterations so the timeout
        // failure can say WHY the wait never greened (below-the-fold
        // element with a drifted snapshot frame, which produces a
        // wait-pass → tap-miss pair).
        let mut tree_hit_offscreen = false;
        let mut stillness = poll::Stillness::new(self.give_up_when_still);
        let mut in_background = app_away::Away::default();
        loop {
            let look = budget.look();
            let read = match self.runner.get_tree(include).await {
                Ok(tree) => Ok(tree.root),
                Err(e) => Err(self.refused(e).await),
            };
            match read {
                Ok(tree) => {
                    in_background.seen();
                    if let Some(node) = resolve_selector_compiled(&tree, selector, &ctx) {
                        // Live on-screen confirmation.
                        // Snapshot frames drift under iOS 26.5 + RN
                        // Fabric; the resolver's frame∩viewport filter
                        // can pass an element that is actually below
                        // the fold. One live probe per tree hit keeps
                        // wait_for / scrollUntilVisible / tapOn in
                        // agreement on "visible".
                        //
                        // A probe that could not be asked is one more
                        // transport failure: keep polling, and surface it
                        // if the budget runs out on it.
                        let matched = [node];
                        match self.confirm_on_screen(&matched, include).await {
                            Ok(true) => return Ok(node.clone()),
                            Ok(false) => tree_hit_offscreen = true,
                            Err(Refused::NoRoute(e)) => return Err(e),
                            Err(Refused::Otherwise(e)) => {
                                if start.elapsed() >= timeout {
                                    return Err(e);
                                }
                                last_transport_err = Some(e);
                                sleep(poll::pause_after(start.elapsed())).await;
                                continue;
                            }
                        }
                    }
                    let still = stillness.still_for_the_limit(poll::fingerprint(&tree));
                    if still || budget.spent_by(look) {
                        let screen = screen_facts(&tree, 10);
                        let suggestions = aim::suggestions_for(&tree, selector);
                        let hint = wait_miss_hint(selector, tree_hit_offscreen);
                        return Err(ExpectationFailure::new(
                            FailureInit {
                                code: Some(FailureCode::Timeout),
                                message: if still {
                                    poll::gave_up_still(
                                        &describe_selector(selector),
                                        start.elapsed(),
                                        stillness.limit(),
                                    )
                                } else {
                                    format!(
                                        "waitFor({}) timed out after {:?}",
                                        describe_selector(selector),
                                        timeout
                                    )
                                },
                                selector: Some(selector.clone()),
                                suggestions,
                                hint,
                                ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
                            }
                            .with_screen(screen),
                        ));
                    }
                    last_transport_err = None;
                }
                Err(Refused::NoRoute(e)) => return Err(e),
                Err(Refused::Otherwise(e)) => {
                    if in_background.gives_up(&e) {
                        return Err(e);
                    }
                    if start.elapsed() >= timeout {
                        return Err(last_transport_err.unwrap_or(e));
                    }
                    last_transport_err = Some(e);
                }
            }
            sleep(poll::pause_after(start.elapsed())).await;
        }
    }

    // ---- lifecycle -----------------------------------------------------

    /// Idempotent close hook. The current implementation has no
    /// sidecar / no cache to tear down; reserved for future use.
    pub async fn dispose(&self) -> Result<(), ExpectationFailure> {
        Ok(())
    }
}

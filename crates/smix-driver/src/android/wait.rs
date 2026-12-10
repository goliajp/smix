use super::*;

impl AndroidDriver {
    pub(super) async fn wait_for_inner(
        &self,
        selector: &Selector,
        timeout: Duration,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        // poll the tree up to `timeout`; an app with no window on screen ends it sooner
        let budget = crate::poll::Budget::new(timeout);
        let mut stillness = crate::poll::Stillness::new(self.give_up_when_still);
        let mut away = crate::app_away::Away::default();
        let app = self.runner.target_bundle_id().map(str::to_string);
        loop {
            let look = budget.look();
            let tree = self.tree(include).await?;
            if let Some(node) = resolve_selector(&tree, selector) {
                return Ok(node.clone());
            }
            if let Some(e) = crate::app_away::check(app.as_deref(), &tree, &mut away) {
                return Err(e);
            }
            let still = stillness.still_for_the_limit(crate::poll::fingerprint(&tree));
            if still || budget.spent_by(look) {
                // suggestions scan the whole tree: an Android dump leads with
                // the system bars, so the first ten named nodes are all chrome
                // and "Did you mean" would never see the app's own elements
                let candidates = collect_visible_summaries(&tree, DEFAULT_VISIBLE_LIMIT);
                let target = crate::miss_target::asked(selector);
                let suggestions =
                    smix_selector_resolver::failure::suggestions_for(target.as_ref(), &candidates);
                return Err(ExpectationFailure::new(
                    FailureInit {
                        code: Some(FailureCode::ElementNotFound),
                        message: if still {
                            format!(
                                "{}{}",
                                crate::poll::gave_up_still(
                                    &describe_selector(selector),
                                    budget.elapsed(),
                                    stillness.limit(),
                                ),
                                self.reader_caveat().await,
                            )
                        } else {
                            format!(
                                "AndroidDriver::wait_for timeout after {}ms: {}{}",
                                timeout.as_millis(),
                                describe_selector(selector),
                                self.reader_caveat().await,
                            )
                        },
                        selector: Some(selector.clone()),
                        suggestions,
                        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                    }
                    .with_screen(screen_facts(&tree, 10)),
                ));
            }
            tokio::time::sleep(budget.pause()).await;
        }
    }
}

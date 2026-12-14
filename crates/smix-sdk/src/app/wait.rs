use crate::*;

impl App {
    /// Bring an app to the front.
    ///
    /// On iOS this asks the simulator whether the bundle is installed
    /// before asking the runner to activate it. XCUITest's `.activate()`
    /// does not fail on a bundle that is not there -- it waits on the
    /// main actor for an app that will never arrive, and everything the
    /// runner is asked afterwards waits with it until XCTest's watchdog
    /// kills the whole test. One flow naming an Android package did that
    /// to the release corpus on 2026-08-29 and took twenty-three later
    /// flows down with it, each reporting `runner unreachable` -- true,
    /// and about the wrong thing.
    ///
    /// The runner cannot defend itself once `.activate()` is called, so
    /// the question is asked here, where the device is known.
    pub async fn foreground(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        if let (Some(simctl), Some(udid)) = (self.device.as_ios_simctl(), self.udid.as_deref()) {
            let installed = simctl
                .app_is_installed(udid, bundle_id)
                .await
                .map_err(simctl_to_failure)?;
            if !installed {
                return Err(simctl_to_failure(
                    smix_simctl::DeviceControlError::AppNotInstalled {
                        bundle_id: bundle_id.to_string(),
                        udid: udid.to_string(),
                        readings: None,
                    },
                ));
            }
        }
        self.driving()?.foreground(bundle_id).await
    }

    pub async fn wait_for(
        &self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<A11yNode, ExpectationFailure> {
        match self.driving()?.wait_for(selector, timeout, None).await {
            Err(e) if e.code == FailureCode::Timeout => {
                Err(self.with_keyboard_setting(selector, e).await)
            }
            other => other,
        }
    }

    /// Adds the simulator's keyboard-minimization setting to a keyboard
    /// wait that ran out, when that setting is on — as a fact beside the
    /// verdict, not as its cause. Asked only here, on the failure path:
    /// one `simctl spawn` per failed keyboard wait.
    ///
    /// A setting that could not be read leaves the failure as it was —
    /// the wait's own verdict stands, and the read is a note on it.
    async fn with_keyboard_setting(
        &self,
        selector: &Selector,
        mut failure: ExpectationFailure,
    ) -> ExpectationFailure {
        let (Some(simctl), Some(udid)) = (self.device.as_ios_simctl(), self.udid.as_deref()) else {
            return failure;
        };
        if !keyboard_note::waits_for_keyboard(selector) {
            return failure;
        }
        let setting = simctl.keyboard_minimization(udid).await.ok().flatten();
        if let Some(note) = keyboard_minimized_note(selector, setting, udid) {
            failure.hint = Some(match failure.hint.take() {
                Some(h) => format!("{note} {h}"),
                None => note,
            });
        }
        failure
    }

    /// Assert that the selector matches a visible element, looked for for
    /// `look_for`, zero being one look. Re-uses `wait_for` semantics with
    /// the `NotVisible` failure code; an `ocrText` is read off the pixels
    /// and the tree is not asked.
    pub async fn assert_visible(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        if let Selector::OcrText { .. } = selector {
            return match smix_driver::locate_for(self.driving()?, selector, look_for).await {
                Err(e) if e.code == FailureCode::ElementNotFound => {
                    Err(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::NotVisible),
                        message: format!(
                            "expect.toBeVisible: not visible — {}",
                            describe_selector(selector)
                        ),
                        selector: Some(selector.clone()),
                        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
                    }))
                }
                read => read.map(|_| ()),
            };
        }
        match self.driving()?.wait_for(selector, look_for, None).await {
            Ok(_) => Ok(()),
            Err(e) if e.code == FailureCode::Timeout => Err(self
                .with_keyboard_setting(
                    selector,
                    ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::NotVisible),
                message: match unevaluable_form(selector) {
                    // A false red rather than a false green — but the
                    // reader still deserves to know that part of what
                    // they wrote was never looked at.
                    Some(form) => format!(
                        "expect.toBeVisible: not visible — {}. Note: `{form}` is not                          read from the accessibility tree and this verb has no path                          that evaluates it, so that part was never checked. `tapOn`,                          `extendedWaitUntil` and `scrollUntilVisible` do evaluate it.",
                        describe_selector(selector)
                    ),
                    None => format!(
                        "expect.toBeVisible: not visible — {}",
                        describe_selector(selector)
                    ),
                },
                selector: Some(selector.clone()),
                suggestions: e.suggestions.clone(),
                ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
            }
            .with_screen_from(&e)),
                )
                .await),
            Err(e) => Err(e),
        }
    }

    /// Assert that the matched element has `enabled = true`.
    pub async fn assert_enabled(&self, selector: &Selector) -> Result<(), ExpectationFailure> {
        let node = self
            .driving()?
            .find_one(selector, None)
            .await?
            .ok_or_else(|| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::ElementNotFound),
                    message: format!(
                        "expect.toBeEnabled: not found — {}",
                        describe_selector(selector)
                    ),
                    selector: Some(selector.clone()),
                    ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                })
            })?;
        if !node.enabled {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::NotEnabled),
                message: format!(
                    "expect.toBeEnabled: disabled — {}",
                    describe_selector(selector)
                ),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(FailureCode::NotEnabled.usual_cause())
            }));
        }
        Ok(())
    }

    /// Assert that some element's text, label or other text field matches
    /// the literal: a "page rendered" check without a selector tree.
    pub async fn assert_text(&self, literal: &str) -> Result<(), ExpectationFailure> {
        self.assert_visible(&text(literal), TargetLook::usual())
            .await
    }
}

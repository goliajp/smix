//! Fixtures, expected signals and a clean log.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Dispatch [`Step::Fixture`].
    ///
    /// Sequence:
    ///   1. Look up `id` in the attached fixture registry
    ///   2. Tap the qa-bubble toggle (a11y id `qa-bubble-toggle`)
    ///   3. Tap the chip by `testID`
    ///   4. Await the chip's declared signal via metro tail
    ///   5. Tap the qa-bubble toggle again to close the overlay
    ///
    /// Missing registry → DriverError with actionable hint.
    pub(crate) async fn run_fixture(
        &mut self,
        id: &str,
        timeout_override: Option<u64>,
    ) -> Result<RunStepReport, RunError> {
        let registry = self.fixture_registry.as_ref().ok_or_else(|| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: format!("fixture `{id}` used but no fixture registry attached"),
                hint: Some(
                    "pass `--fixture-registry <path>`, the JSON file that names the fixtures"
                        .into(),
                ),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let decl = registry.require(id).map_err(|e| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: format!("{e}"),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let tail = self.metro_tail.as_ref().ok_or_else(|| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: format!(
                    "fixture `{id}` requires metro tail to await its signal — set `metroLog.url` in `.smix/config.yaml` or pass `--metro-log-url`"
                ),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;

        let toggle_selector = smix_selector::Selector::Id {
            id: "qa-bubble-toggle".into(),
            modifiers: smix_selector::Modifiers::default(),
        };
        let chip_selector = smix_selector::Selector::Id {
            id: decl.test_id.clone(),
            modifiers: smix_selector::Modifiers::default(),
        };

        // 2. open overlay
        self.app.tap(&toggle_selector, TargetLook::usual()).await?;
        // 3. tap chip
        self.app.tap(&chip_selector, TargetLook::usual()).await?;
        // 4. await signal
        let matcher = smix_metro_log::SignalMatcher::new(
            &decl.signal.regex,
            decl.signal
                .level
                .as_deref()
                .map(smix_metro_log::LogLevel::parse),
        )
        .map_err(|e| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::Timeout),
                message: format!("fixture `{id}` signal regex compile: {e}"),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let timeout_ms = timeout_override.unwrap_or(decl.timeout_ms);
        let outcome = tail
            .await_signal(
                &matcher,
                std::time::Duration::from_millis(timeout_ms),
                smix_metro_log::Window::SinceRun,
            )
            .await;
        // 5. always close overlay, regardless of outcome
        let _ = self.app.tap(&toggle_selector, TargetLook::usual()).await;
        outcome.map_err(|e| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::Timeout),
                message: format!("fixture `{id}` timed out: {e}"),
                hint: Some(format!(
                    "chip {} tapped but expected signal /{}/ not observed within {timeout_ms}ms",
                    decl.test_id, decl.signal.regex
                )),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::Timeout.usual_cause())
            }))
        })?;
        Ok(RunStepReport::Ok)
    }

    /// Dispatch [`Step::ExpectSignal`] against the
    /// attached metro tail.
    pub(crate) async fn run_expect_signal(
        &mut self,
        regex: &str,
        level: Option<&str>,
        timeout_ms: u64,
        window: crate::SignalWindow,
    ) -> Result<RunStepReport, RunError> {
        let tail = self.metro_tail.as_ref().ok_or_else(|| RunError::Sdk(
            smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: "expect.signal used but no metro log tail attached — set `metroLog.url` in `.smix/config.yaml` or pass `--metro-log-url`".into(),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            })
        ))?;
        let matcher =
            smix_metro_log::SignalMatcher::new(regex, level.map(smix_metro_log::LogLevel::parse))
                .map_err(|e| {
                RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                    code: Some(smix_sdk::FailureCode::Timeout),
                    message: format!("expect.signal: regex compile: {e}"),
                    ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
                }))
            })?;
        let ml_window = self.signal_window_to_ml(window);
        match tail
            .await_signal(
                &matcher,
                std::time::Duration::from_millis(timeout_ms),
                ml_window,
            )
            .await
        {
            Ok(_) => Ok(RunStepReport::Ok),
            Err(e) => Err(RunError::Sdk(smix_sdk::ExpectationFailure::new(
                smix_sdk::FailureInit {
                    code: Some(smix_sdk::FailureCode::Timeout),
                    message: format!("expect.signal timeout: {e}"),
                    hint: Some(format!(
                        "no metro log line matched /{regex}/ within {timeout_ms}ms (window={window:?}); check the app is emitting the expected signal"
                    )),
                    ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::Timeout.usual_cause())
                },
            ))),
        }
    }

    pub(crate) async fn run_expect_signals(
        &mut self,
        signals: &[crate::SignalMatch],
        order: crate::SignalOrderKind,
        timeout_ms: u64,
        window: crate::SignalWindow,
    ) -> Result<RunStepReport, RunError> {
        let tail = self.metro_tail.as_ref().ok_or_else(|| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: "expect.signals used but no metro log tail attached".into(),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let matchers: Result<Vec<_>, _> = signals
            .iter()
            .map(|s| {
                smix_metro_log::SignalMatcher::new(
                    &s.regex,
                    s.level.as_deref().map(smix_metro_log::LogLevel::parse),
                )
            })
            .collect();
        let matchers = matchers.map_err(|e| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::Timeout),
                message: format!("expect.signals: regex compile: {e}"),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let ml_order = match order {
            crate::SignalOrderKind::Any => smix_metro_log::SignalOrder::Any,
            crate::SignalOrderKind::Strict => smix_metro_log::SignalOrder::Strict,
        };
        let ml_window = self.signal_window_to_ml(window);
        match tail
            .await_signals(
                &matchers,
                ml_order,
                std::time::Duration::from_millis(timeout_ms),
                ml_window,
            )
            .await
        {
            Ok(_) => Ok(RunStepReport::Ok),
            Err(e) => Err(RunError::Sdk(smix_sdk::ExpectationFailure::new(
                smix_sdk::FailureInit {
                    code: Some(smix_sdk::FailureCode::Timeout),
                    message: format!("expect.signals failed: {e}"),
                    ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::Timeout.usual_cause())
                },
            ))),
        }
    }

    pub(crate) async fn run_expect_log_clean(
        &mut self,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let tail = self.metro_tail.as_ref().ok_or_else(|| {
            RunError::Sdk(smix_sdk::ExpectationFailure::new(smix_sdk::FailureInit {
                code: Some(smix_sdk::FailureCode::DriverError),
                message: "expect.logClean used but no metro log tail attached".into(),
                ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })?;
        let violations = tail.assert_clean();
        if violations.is_empty() {
            Ok(RunStepReport::Ok)
        } else {
            for v in &violations {
                warnings.push(format!("log-hygiene: [{:?}] {}", v.level, v.message));
            }
            Err(RunError::Sdk(smix_sdk::ExpectationFailure::new(
                smix_sdk::FailureInit {
                    code: Some(smix_sdk::FailureCode::Timeout),
                    message: format!(
                        "expect.logClean failed: {} non-allowlisted log entr{}",
                        violations.len(),
                        if violations.len() == 1 { "y" } else { "ies" }
                    ),
                    ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::App)
                },
            )))
        }
    }

    pub(crate) fn signal_window_to_ml(
        &self,
        window: crate::SignalWindow,
    ) -> smix_metro_log::Window {
        match window {
            crate::SignalWindow::SinceRun => smix_metro_log::Window::SinceRun,
            crate::SignalWindow::SinceStep { since_step } => {
                let ms = self.step_ms_cursors.get(since_step).copied().unwrap_or(0);
                smix_metro_log::Window::SinceMs(ms)
            }
            crate::SignalWindow::LastMs { last_ms } => smix_metro_log::Window::LastMs(last_ms),
        }
    }
}

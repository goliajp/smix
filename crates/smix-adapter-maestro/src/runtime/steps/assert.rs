//! Assertions, waits and checks.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    pub(crate) async fn run_wait_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::WaitForAnimationToEnd(crate::WaitForAnimationToEndArgs { ceiling_ms }) => {
                match crate::stillness::until_still(self.app, &self.quiescence, *ceiling_ms).await? {
                    crate::stillness::Stillness::Settled => {}
                    // Not a failure. A screen that never settles is usually
                    // a spinner or a caret the flow doesn't care about, and
                    // failing here would make the verb unusable on any screen
                    // with one.
                    crate::stillness::Stillness::StillMoving => warnings.push(format!(
                        "waitForAnimationToEnd: the screen was still moving after {ceiling_ms}ms; carrying on. Raise the ceiling if the animation really is longer."
                    )),
                    // Same answer, different reason, and the reason has to
                    // be in the caller's terms: the pacer's internal state
                    // is not something a flow author can act on, and
                    // reporting it sent one consumer looking at their own
                    // image diffs for a day.
                    crate::stillness::Stillness::NeverObserved => warnings.push(format!(
                        "waitForAnimationToEnd: never got a look at the screen in {ceiling_ms}ms — the device's capture path was refusing frames for the whole window, so nothing here saw whether it settled. Carrying on. This is about the device, not the flow: a simulator that has been up long enough to go slow is the usual cause."
                    )),
                }
                Ok(RunStepReport::Ok)
            }
            Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
                selector,
                timeout_ms,
                expect_visible,
            }) => {
                // Desugar LocalizedText by current locale.
                let desugared = self.desugar_localized_text(selector);
                let timeout = Duration::from_millis(*timeout_ms);
                let result = if *expect_visible {
                    // OCR + Fallback support inside extendedWaitUntil.
                    // Dispatching every selector shape to
                    // `app.wait_for` would use the tree resolver,
                    // which silently skips OcrText members inside a
                    // Fallback chain — OCR would never fire during the
                    // poll window. So:
                    //   - Fallback chain containing OcrText → poll
                    //     both tree-resolvable subs AND OCR subs per
                    //     iteration; first hit wins.
                    //   - Standalone OcrText → poll `find_by_text_ocr`
                    //     within the timeout budget.
                    //   - Everything else → plain tree-based path.
                    self.wait_for_visible_with_ocr(&desugared, timeout).await
                } else {
                    self.wait_until_gone(&desugared, timeout, warnings).await
                };
                // Unconditional screenshot + tree JSON capture on wait
                // timeout, even without `--debug-output`. Without a
                // visual + tree snapshot at the failure moment,
                // triaging tree-degradation on iOS 26.5 + RN Fabric
                // means eyeballing metro logs and inferring. Every
                // `extendedWaitUntil` timeout attaches a WRITTEN path
                // to the failure hint. Sink dir: `.smix/timeouts/` in
                // CWD when writeable, else
                // `~/.local/share/smix/timeouts/`. Best-effort — any
                // I/O / screenshot / tree error is logged but does
                // not affect the failure verdict.
                match result {
                    Ok(_) => Ok(RunStepReport::Ok),
                    Err(err) => {
                        if is_timeout_error(&err) {
                            let hint = self.capture_timeout_dump("extendedWaitUntil").await;
                            Err(annotate_timeout_error(err, hint))
                        } else {
                            Err(err)
                        }
                    }
                }
            }
            Step::AssertVisible(crate::AssertVisibleArgs { selector }) => {
                // Desugar LocalizedText by current locale.
                let desugared = self.desugar_localized_text(selector);
                if matches!(&*desugared, Selector::OcrText { .. }) {
                    // OCR answers "are these words on screen"; the tree cannot
                    if self
                        .point_for_unreadable(&desugared, smix_driver::TargetLook::usual())
                        .await?
                        .is_none()
                    {
                        return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::NotVisible),
                            message: format!(
                                "expect.toBeVisible: OCR did not find it — {}",
                                smix_selector::describe_selector(&desugared)
                            ),
                            selector: Some((*desugared).clone()),
                            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
                        })));
                    }
                    return Ok(RunStepReport::Ok);
                }
                let asserted = self.app.assert_visible(&desugared).await;
                crate::popup_tap::or_a_popup_saying(self.app, &desugared, asserted, warnings)
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::AssertNotVisible(crate::AssertNotVisibleArgs { selector }) => {
                let desugared = self.desugar_localized_text(selector);
                // Match maestro CLI implicit retry semantics: wait the
                // usual bound for the element to disappear. SwiftUI sheet/alert/
                // confirmation-dialog dismiss animations take 200-700ms, and
                // a bare one-shot assert_not_visible races them.
                self.app
                    .absent(&desugared, smix_driver::TargetLook::usual())
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::NeverVisible(crate::NeverVisibleArgs {
                selector,
                during,
                opts,
            }) => {
                let target = self.desugar_localized_text(selector).into_owned();
                let result = self.run_never_visible(&target, during, warnings).await;
                block_outcome("neverVisible", opts, result)
            }
            Step::Stays(crate::StaysArgs {
                condition,
                span,
                opts,
            }) => {
                let result = self.run_stays(condition, span, warnings).await;
                block_outcome("stays", opts, result)
            }
            Step::ExtendedWaitUntilShown(crate::ExtendedWaitUntilShownArgs {
                shown,
                timeout_ms,
            }) => {
                self.wait_until_shown(shown, Duration::from_millis(*timeout_ms))
                    .await
            }
            Step::RememberBounds(crate::RememberBoundsArgs { selector, name }) => {
                let desugared = self.desugar_localized_text(selector);
                let box_now = self.bounds_in_points(&desugared).await?;
                self.remembered_bounds.insert(name.clone(), box_now);
                Ok(RunStepReport::Ok)
            }
            Step::AssertBoundsUnchanged(crate::AssertBoundsUnchangedArgs {
                selector,
                was,
                within_dp,
            }) => {
                let Some(kept) = self.remembered_bounds.get(was).copied() else {
                    let known: Vec<String> = self
                        .remembered_bounds
                        .keys()
                        .map(|k| format!("`{k}`"))
                        .collect();
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::AssertionFailed),
                        message: format!(
                            "assertBoundsUnchanged: nothing was remembered as `{was}` — {}",
                            if known.is_empty() {
                                "no `rememberBounds` has run yet in this flow".to_string()
                            } else {
                                format!("remembered so far: {}", known.join(", "))
                            }
                        ),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                };
                let desugared = self.desugar_localized_text(selector);
                let box_now = self.bounds_in_points(&desugared).await?;
                match smix_sdk::bounds_moved(kept, box_now, *within_dp) {
                    None => Ok(RunStepReport::Ok),
                    Some(m) => Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::AssertionFailed),
                        message: format!(
                            "assertBoundsUnchanged: {} moved since it was remembered as `{was}` \
                             (device-independent pixels) — was {}, now {}; x {:+.1}, y {:+.1}, \
                             width {:+.1}, height {:+.1}; the largest change is {:.1}, allowed {:.1}",
                            smix_selector::describe_selector(&desugared),
                            describe_box(kept),
                            describe_box(box_now),
                            m.dx,
                            m.dy,
                            m.dw,
                            m.dh,
                            m.largest(),
                            within_dp
                        ),
                        selector: Some((*desugared).clone()),
                        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
                    }))),
                }
            }
            _ => unreachable!("run_step routes only wait steps here"),
        }
    }

    pub(crate) async fn run_check_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::WebViewEval(crate::WebViewEvalArgs { js, assert_eq }) => {
                let result = self.app.webview_eval(js).await?;
                if let Some(expected) = assert_eq
                    && &result != expected
                {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::AssertionFailed),
                        message: format!(
                            "webview_eval assert_eq mismatch: got {result}, expected {expected}"
                        ),
                        hint: Some(format!(
                            "Eval'd `{}` returned {result}, not the expected value",
                            crate::preview::head(js, 80)
                        )),
                        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
                    })));
                }
                Ok(RunStepReport::Ok)
            }
            Step::AssertTrue(crate::AssertTrueArgs { expr }) => {
                let evaluated = self.eval_expression(expr, "assertTrue", warnings)?;
                if !evaluated.read.is_truthy() {
                    let value = match &evaluated.read {
                        crate::Read::Value(value) => format!("{value:?}"),
                        crate::Read::Undefined(_) => "undefined".to_string(),
                    };
                    let names = evaluated.never_set();
                    let never_set = expressions::never_set_words(&names);
                    let cause = if names.is_empty() {
                        FailureCode::AssertionFailed.usual_cause()
                    } else {
                        smix_sdk::Cause::Flow
                    };
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::AssertionFailed),
                        message: format!(
                            "assertTrue: expression evaluated to {value}, expected truthy — source: {expr}{never_set}"
                        ),
                        suggestions: vec![
                            "Verify `output.*` referenced in the expression".to_string(),
                            "yaml expression engine supports == != && || ! () output.x .contains()"
                                .to_string(),
                        ],
                        ..FailureInit::caused_by(cause)
                    })));
                }
                Ok(RunStepReport::Ok)
            }
            Step::AssertCondition(crate::AssertConditionArgs { condition }) => {
                let png = self.app.screenshot().await?;
                let verdict = smix_ai_tier::judge(&png, condition, &self.ai_cfg).await?;
                if !verdict.pass {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::AssertionFailed),
                        message: format!(
                            "[AI · non-deterministic] assertCondition did not hold: {condition} — the judge saw: {}",
                            verdict.reason
                        ),
                        hint: Some(
                            "this verdict is a judgement rather than a measurement; another run may answer differently"
                                .into(),
                        ),
                        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
                    })));
                }
                Ok(RunStepReport::Ok)
            }
            Step::ExtractWithAI(crate::ExtractWithAIArgs { into, fields }) => {
                let png = self.app.screenshot().await?;
                let extracted = smix_ai_tier::extract(&png, fields, &self.ai_cfg).await?;
                for (field, value) in extracted {
                    // The output store is flat — no nested objects — so `into`
                    // is a key prefix, not an object. Read a field back with
                    // `${output["order.total"]}`.
                    self.output
                        .insert(format!("{into}.{field}"), crate::ExprValue::String(value));
                }
                Ok(RunStepReport::Ok)
            }
            Step::ExpectSignal(crate::ExpectSignalArgs {
                regex,
                level,
                timeout_ms,
                window,
            }) => {
                self.run_expect_signal(regex, level.as_deref(), *timeout_ms, *window)
                    .await
            }
            Step::ExpectSignals(crate::ExpectSignalsArgs {
                signals,
                order,
                timeout_ms,
                window,
            }) => {
                self.run_expect_signals(signals, *order, *timeout_ms, *window)
                    .await
            }
            Step::ExpectLogClean => self.run_expect_log_clean(warnings).await,
            _ => unreachable!("run_step routes only check steps here"),
        }
    }
}

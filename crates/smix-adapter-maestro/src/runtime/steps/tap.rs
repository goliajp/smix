//! A tap on a selector of any form, and whether a selector is on screen.

use crate::runtime::*;
use smix_driver::chain::{self, Ended};

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// One-shot visibility probe. Returns Ok(true) if the
    /// selector matches on the current screen (via tree or OCR). Used
    /// by tapOn poll + scrollUntilVisible poll. Uses `App::find` for
    /// tree-based subs and `App::find_by_text_ocr` for OcrText subs.
    pub(crate) async fn check_selector_visible(
        &mut self,
        sel: &Selector,
    ) -> Result<bool, RunError> {
        // A locale map reaching the resolver matches nothing, and this
        // probe answers a gate: `when.notVisible` would fire because
        // the question was never asked, which is a wrong branch taken
        // in silence rather than an error anyone sees.
        let sel = &self.with_session_locale(&self.desugar_localized_text(sel));
        match sel {
            Selector::OcrText {
                ocr_text, locales, ..
            } => text_was_seen(self.app.find_by_text_ocr(ocr_text, locales).await),
            Selector::Fallback { fallback } => {
                // Tree-based subs first (cheap), then OCR subs.
                for sub in fallback.iter() {
                    if matches!(sub, Selector::OcrText { .. }) {
                        continue;
                    }
                    if was_seen(self.app.find(sub).await)? {
                        return Ok(true);
                    }
                }
                for sub in fallback.iter() {
                    if let Selector::OcrText {
                        ocr_text, locales, ..
                    } = sub
                    {
                        let eff_locales: Vec<String> = if locales.is_empty() {
                            vec![self.last_locale.clone()]
                        } else {
                            locales.clone()
                        };
                        if text_was_seen(self.app.find_by_text_ocr(ocr_text, &eff_locales).await)? {
                            return Ok(true);
                        }
                    }
                }
                Ok(false)
            }
            _ => was_seen(self.app.find(sel).await),
        }
    }

    pub(crate) async fn run_tap(
        &mut self,
        selector: &Selector,
        optional: bool,
        look_for: Duration,
    ) -> Result<RunStepReport, RunError> {
        // Fallback chain: try each sub-selector in order and tap the
        // first hit. Misses record a per-layer trace for an
        // AI-readable suggestion; an all-miss raises ElementNotFound
        // carrying that chain trace as a hint.
        //
        // The chain is walked as a whole within one bound: every layer is
        // looked at once a pass, and a trailing point is touched only when
        // the bound is spent with no other layer there.
        if let Selector::Fallback { fallback } = selector {
            return self.run_tap_fallback(selector, fallback, optional).await;
        }
        // Point is the last-resort direct coord form: dispatch
        // straight to tap_at_coord (IOHID synthesize, same as
        // Step::TapAtPoint).
        if let Selector::Point { nx, ny } = selector {
            self.app.tap_at_coord(*nx, *ny).await?;
            return Ok(RunStepReport::Ok);
        }
        // AnchorRelative bypasses the resolver: the target has no a11y
        // form of its own, only the anchor does, so the touch goes to the
        // anchor's centre plus (dx, dy) — refused when that is off screen.
        if let Selector::AnchorRelative { anchor, .. } = selector {
            let target = crate::drag::Through(self.app);
            return match smix_driver::locate_for(&target, selector, look_for).await {
                Ok((nx, ny)) => {
                    self.app.tap_at_coord(nx, ny).await?;
                    Ok(RunStepReport::Ok)
                }
                Err(e) if e.code != FailureCode::ElementNotFound => Err(RunError::Sdk(e)),
                Err(_) => {
                    if optional {
                        Ok(RunStepReport::Skipped {
                            reason: format!(
                                "optional tapOn anchored: anchor not found ({})",
                                smix_sdk::describe_selector(anchor)
                            ),
                        })
                    } else {
                        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::ElementNotFound),
                            message: format!(
                                "tapOn anchored: anchor not found ({})",
                                smix_sdk::describe_selector(anchor)
                            ),
                            selector: Some(selector.clone()),
                            hint: Some(
                                "anchored coord requires the anchor sub-selector to \
                                 resolve to exactly one node; check anchor selector"
                                    .into(),
                            ),
                            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                        })))
                    }
                }
            };
        }
        // OcrText is read off the pixels and touched at the middle of the
        // frame it reads (IOHID synthesize, same as the
        // /tap-at-norm-coord path). It bypasses the resolver and is
        // NOT desugared into Selector::Text, because an element OCR
        // can see may not exist in the a11y tree at all. Empty
        // `locales` falls back to the adapter's last_locale.
        if let Selector::OcrText {
            ocr_text, locales, ..
        } = selector
        {
            let effective_locales: Vec<String> = if locales.is_empty() {
                vec![self.last_locale.clone()]
            } else {
                locales.clone()
            };
            return match self.point_for_unreadable(selector, look_for).await? {
                Some((nx, ny)) => {
                    self.app.tap_at_coord(nx, ny).await?;
                    Ok(RunStepReport::Ok)
                }
                None => {
                    if optional {
                        Ok(RunStepReport::Skipped {
                            reason: format!(
                                "optional tapOn ocrText: OCR found no match for \"{ocr_text}\" (locales={effective_locales:?})"
                            ),
                        })
                    } else {
                        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::ElementNotFound),
                            message: format!(
                                "tapOn ocrText: OCR found no match for \"{ocr_text}\""
                            ),
                            selector: Some(selector.clone()),
                            hint: Some(
                                "Apple Vision OCR returned 0 matching observations; check \
                                 spelling / recognition language / surface contrast"
                                    .into(),
                            ),
                            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                        })))
                    }
                }
            };
        }
        // Desugar LocalizedText → Text by last_locale before all
        // routing below.
        let desugared = self.desugar_localized_text(selector);
        let selector: &Selector = &desugared;
        // SwiftUI modal dismiss ids route via App::tap_xcui (swift
        // /tap-by-id → XCUIElement-anchored coord.tap) to match the
        // SDK self-path. This branch exists for capability parity —
        // the adapter must not quietly downgrade an SDK capability —
        // and does NOT address the underlying iOS 17+ behavior where a
        // SwiftUI .sheet / .alert / .confirmationDialog /
        // .fullScreenCover binding doesn't fire from
        // XCUIElement.tap(). Only Id-form selectors with default
        // modifiers route through tap_xcui; Text/Label/Role and
        // Id-with-modifiers selectors keep the default tap path.
        if let Selector::Id { id, modifiers } = selector
            && modifiers == &smix_sdk::Modifiers::default()
            && is_swiftui_modal_dismiss_id(id)
        {
            return match self.app.tap_xcui(id).await {
                Ok(()) => Ok(RunStepReport::Ok),
                Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                    Ok(RunStepReport::Skipped {
                        reason: format!(
                            "optional tapOn (modal-dismiss tap_xcui): element not found ({}); skipped",
                            smix_sdk::describe_selector(selector)
                        ),
                    })
                }
                Err(e) => Err(RunError::Sdk(e)),
            };
        }
        // Auto-scroll on tab tap: SwiftUI tab-bar ids (`v2-tab-*`)
        // route via App::tap_xcui so the tap survives a fixture where
        // the bar wraps into a ScrollView. maestro CLI's `tapOn id:`
        // is static, so this routing keeps the adapter ahead of
        // maestro on the tab-navigation path. Deliberately scoped to
        // the SwiftUI tab namespace: tap_xcui does not fire onPress on
        // an RN Pressable, and RN is not in the fixture id space, so
        // widening this branch would risk that regression.
        if let Selector::Id { id, modifiers } = selector
            && modifiers == &smix_sdk::Modifiers::default()
            && is_swiftui_navigation_or_tab_id(id)
        {
            return match self.app.tap_xcui(id).await {
                Ok(()) => Ok(RunStepReport::Ok),
                Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                    Ok(RunStepReport::Skipped {
                        reason: format!(
                            "optional tapOn (nav-tab tap_xcui): element not found ({}); skipped",
                            smix_sdk::describe_selector(selector)
                        ),
                    })
                }
                Err(e) => Err(RunError::Sdk(e)),
            };
        }
        let result = self.app.tap(selector, look_for).await;
        match result {
            Ok(()) => Ok(RunStepReport::Ok),
            Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                Ok(RunStepReport::Skipped {
                    reason: format!(
                        "optional tapOn: element not found ({}); skipped",
                        smix_sdk::describe_selector(selector)
                    ),
                })
            }
            Err(e) => Err(RunError::Sdk(e)),
        }
    }

    pub(crate) async fn run_tap_fallback(
        &mut self,
        selector: &Selector,
        fallback: &[Selector],
        optional: bool,
    ) -> Result<RunStepReport, RunError> {
        let bound = self.chain_bound;
        self.run_tap_chain(selector, fallback, optional, bound)
            .await
    }

    /// Walk `chain` within `bound`, then touch a trailing point if no other
    /// layer was there; every walk is listed and said, however it ended.
    async fn run_tap_chain(
        &mut self,
        selector: &Selector,
        chain: &[Selector],
        optional: bool,
        bound: Duration,
    ) -> Result<RunStepReport, RunError> {
        let (layers, last) = chain::layers_and_last_resort(chain);
        let mut pass = TapPass {
            runner: self,
            layers,
            trace: Vec::new(),
        };
        // a chain that is one point has nothing to look for: it is touched at once
        let walk = if layers.is_empty() {
            Ok(chain::Walked {
                hit: None,
                passes: 1,
                spent: Duration::ZERO,
            })
        } else {
            chain::walked(bound, &mut pass).await
        };
        let trace = pass.trace;
        let said = |i: usize| smix_sdk::describe_selector(&chain[i]);
        let (ended, outcome): (Ended, Result<RunStepReport, RunError>) = match walk {
            // a layer failed in a way that is not "not there": the chain ended on it
            Err(stopped) => (
                Ended::Failed {
                    layer: stopped.layer,
                    selector: said(stopped.layer),
                    pass: stopped.pass,
                },
                Err(stopped.failure),
            ),
            Ok(walked) => match (walked.hit, last) {
                (Some(hit), _) => (Ended::Hit(hit), Ok(RunStepReport::Ok)),
                (None, Some((i, (nx, ny)))) => match self.app.tap_at_coord(nx, ny).await {
                    Ok(_) => (
                        Ended::Hit(chain::Hit {
                            layer: i,
                            selector: said(i),
                            pass: walked.passes,
                        }),
                        Ok(RunStepReport::Ok),
                    ),
                    Err(e) => (
                        Ended::Failed {
                            layer: i,
                            selector: said(i),
                            pass: walked.passes,
                        },
                        Err(RunError::Sdk(e)),
                    ),
                },
                (None, None) => (
                    Ended::Missed {
                        passes: walked.passes,
                    },
                    chain_missed(
                        selector,
                        chain.len(),
                        optional,
                        bound,
                        (walked.passes, walked.spent),
                        &trace,
                    ),
                ),
            },
        };
        eprintln!("{}", ended.line());
        self.chains_walked.push((self.running_step, ended));
        outcome
    }
}

/// One pass over a chain's layers in a flow: each layer is a tap that looks
/// once.
struct TapPass<'r, 'a, A: AppLike + ?Sized> {
    runner: &'r mut Adapter<'a, A>,
    layers: &'r [Selector],
    trace: Vec<String>,
}

#[async_trait]
impl<A: AppLike + ?Sized> chain::Pass for TapPass<'_, '_, A> {
    type Hit = chain::Hit;
    type Failure = RunError;

    async fn look(
        &mut self,
        pass: u32,
    ) -> Result<Option<chain::Hit>, chain::LayerFailed<RunError>> {
        self.trace.clear();
        for (i, layer) in self.layers.iter().enumerate() {
            let said = smix_sdk::describe_selector(layer);
            match Box::pin(self.runner.run_tap(layer, true, Duration::ZERO)).await {
                Ok(RunStepReport::Ok) => {
                    return Ok(Some(chain::Hit {
                        layer: i,
                        selector: said,
                        pass,
                    }));
                }
                Ok(RunStepReport::Skipped { reason }) => self.trace.push(format!(
                    "fallback[{i}] {said} MISS: {}",
                    fallback_report::layer_miss(&reason)
                )),
                // a layer under something is not there for this pass
                Err(RunError::Sdk(e)) if e.code == FailureCode::NotVisible => {
                    self.trace.push(format!(
                        "fallback[{i}] {said} MISS: covered ({})",
                        fallback_report::layer_miss(&e.message)
                    ))
                }
                Err(failure) => return Err(chain::LayerFailed { layer: i, failure }),
                Ok(RunStepReport::Set(_) | RunStepReport::ExpandedSubflow { .. }) => self
                    .trace
                    .push(format!("fallback[{i}] {said} unexpected report")),
            }
        }
        Ok(None)
    }
}

/// What a chain no layer of which was there says: skipped when optional,
/// else not found, with the last pass's trace.
fn chain_missed(
    selector: &Selector,
    layers: usize,
    optional: bool,
    bound: Duration,
    (passes, spent): (u32, Duration),
    trace: &[String],
) -> Result<RunStepReport, RunError> {
    let took = format!(
        "{} ({})",
        fallback_report::chain_took(spent, passes),
        smix_sdk::target_looked::for_how_long(bound)
    );
    if optional {
        return Ok(RunStepReport::Skipped {
            reason: format!(
                "optional tapOn fallback chain: all {layers} layers missed in {took}; trace=[{}]",
                trace.join("; ")
            ),
        });
    }
    Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("tapOn fallback chain: all {layers} layers missed in {took}"),
        selector: Some(selector.clone()),
        hint: Some(format!(
            "Per-layer trace (AI-readable): [{}]. Suggested fixes: 1) have the app set an \
             accessibility identifier and put id: first in the chain; 2) for several locales \
             use a localized text table; 3) where the visible text varies use ocrText:. Keep a \
             point only as the chain's last layer. The whole chain was walked for the bound \
             above, every layer looked at once per pass.",
            trace.join("; ")
        )),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    })))
}

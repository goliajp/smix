//! A tap on a selector of any form.

use super::press_by_mode;
use crate::runtime::*;
use smix_driver::chain::{self, Ended};

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    pub(crate) async fn run_tap(
        &mut self,
        selector: &Selector,
        optional: bool,
        asked: Option<Duration>,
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
            return self
                .run_chain(LayerAct::Tap, selector, fallback, optional, asked)
                .await;
        }
        let look_for = asked.unwrap_or_else(|| {
            smix_driver::TargetLook::of(selector)
                .map_or(Duration::ZERO, smix_driver::TargetLook::default_bound)
        });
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
            let done = match smix_driver::locate_for(&target, selector, look_for).await {
                Ok((nx, ny)) => {
                    self.app.tap_at_coord(nx, ny).await?;
                    return Ok(RunStepReport::Ok);
                }
                Err(e) if e.code != FailureCode::ElementNotFound => e,
                Err(mut absent) => {
                    absent.message = format!("tapOn anchored: {}", absent.message);
                    absent.hint.get_or_insert_with(|| {
                        "anchored coord requires the anchor sub-selector to \
                         resolve to exactly one node; check anchor selector"
                            .into()
                    });
                    absent
                }
            };
            // absent, it is the anchor that was looked for
            let named = if done.code == FailureCode::ElementNotFound {
                anchor
            } else {
                selector
            };
            return self
                .touched_or_skipped("tapOn anchored", named, optional, Err(RunError::Sdk(done)))
                .await;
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
            let place = match self.point_for_unreadable(selector, look_for).await {
                Err(several) => {
                    return self
                        .touched_or_skipped("tapOn ocrText", selector, optional, Err(several))
                        .await;
                }
                Ok(place) => place,
            };
            return match place {
                Some((nx, ny)) => {
                    self.app.tap_at_coord(nx, ny).await?;
                    Ok(RunStepReport::Ok)
                }
                None => {
                    let read_as = if locales.is_empty() {
                        std::slice::from_ref(&self.last_locale)
                    } else {
                        locales
                    };
                    let verb = format!("tapOn ocrText (locales={read_as:?})");
                    let missed = ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::ElementNotFound),
                        message: format!("tapOn ocrText: OCR found no match for \"{ocr_text}\""),
                        selector: Some(selector.clone()),
                        hint: Some(smix_driver::ocr_miss_hint(self.app.platform()).into()),
                        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                    })
                    .sent_no_touch(WhyUntouched::NotThere);
                    self.touched_or_skipped(&verb, selector, optional, Err(RunError::Sdk(missed)))
                        .await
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
            let tapped = self
                .by_id(id, selector, optional, look_for)
                .await
                .map_err(RunError::Sdk);
            return self
                .touched_or_skipped("tapOn (modal-dismiss tap_xcui)", selector, optional, tapped)
                .await;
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
            let tapped = self
                .by_id(id, selector, optional, look_for)
                .await
                .map_err(RunError::Sdk);
            return self
                .touched_or_skipped("tapOn (nav-tab tap_xcui)", selector, optional, tapped)
                .await;
        }
        let tapped = self
            .app
            .tap(selector, look_for)
            .await
            .map_err(RunError::Sdk);
        self.touched_or_skipped("tapOn", selector, optional, tapped)
            .await
    }

    async fn by_id(
        &self,
        id: &str,
        selector: &Selector,
        optional: bool,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        if optional {
            self.press_by(press_by_mode::By::Id(id), selector, true, look_for)
                .await
        } else {
            self.app.tap_xcui(id, look_for).await
        }
    }

    pub(crate) async fn run_chain(
        &mut self,
        act: LayerAct<'_>,
        selector: &Selector,
        fallback: &[Selector],
        optional: bool,
        asked: Option<Duration>,
    ) -> Result<RunStepReport, RunError> {
        let bound = asked.unwrap_or(self.chain_bound);
        self.walk_chain(act, selector, fallback, optional, bound)
            .await
    }

    /// Walk `chain` within `bound`, then touch a trailing point if no other
    /// layer was there; every walk is listed and said, however it ended.
    async fn walk_chain(
        &mut self,
        act: LayerAct<'_>,
        selector: &Selector,
        chain: &[Selector],
        optional: bool,
        bound: Duration,
    ) -> Result<RunStepReport, RunError> {
        let (layers, last) = chain::layers_and_last_resort(chain);
        let mut pass = TapPass {
            runner: self,
            act,
            layers,
            trace: Vec::new(),
            untouched: Vec::new(),
            unread: None,
            several: None,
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
        let (trace, untouched, unread) = (pass.trace, pass.untouched, pass.unread);
        // an optional chain is skipped however its layers were missed
        let several = pass.several.filter(|_| !optional);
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
                (None, Some((i, (nx, ny)))) => match self.act_at(act, nx, ny).await {
                    Ok(()) => (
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
                (None, None) => match (unread, several) {
                    // not there in what was read, and not all was read
                    (Some(unread), _) => (
                        Ended::Missed {
                            passes: walked.passes,
                        },
                        Err(RunError::Sdk(unread)),
                    ),
                    // a layer that is there twice was not missed
                    (None, Some((layer, failure))) => (
                        Ended::Failed {
                            layer,
                            selector: said(layer),
                            pass: walked.passes,
                        },
                        Err(RunError::Sdk(failure)),
                    ),
                    (None, None) => (
                        Ended::Missed {
                            passes: walked.passes,
                        },
                        chain_missed(
                            act.verb(),
                            selector,
                            optional,
                            bound,
                            (walked.passes, walked.spent),
                            &trace,
                            untouched,
                        ),
                    ),
                },
            },
        };
        eprintln!("{}", ended.line());
        self.chains_walked.push((self.running_step, ended));
        outcome
    }
}

/// What a chain does with the first of its layers that is there.
#[derive(Clone, Copy)]
pub(crate) enum LayerAct<'s> {
    Tap,
    DoubleTap,
    LongPress(&'s crate::LongPressOnArgs),
}

impl LayerAct<'_> {
    fn verb(self) -> &'static str {
        match self {
            Self::Tap => "tapOn",
            Self::DoubleTap => "doubleTapOn",
            Self::LongPress(_) => "longPressOn",
        }
    }
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// `act` on one layer, looked for once; skipped when nothing was touched,
    /// but for words read in several places, which fail.
    async fn act_on(
        &mut self,
        act: LayerAct<'_>,
        layer: &Selector,
    ) -> Result<RunStepReport, RunError> {
        let once = Duration::ZERO;
        let ocr = matches!(layer, Selector::OcrText { .. });
        let done = match act {
            LayerAct::Tap if !ocr => return self.run_tap(layer, true, Some(once)).await,
            LayerAct::Tap => self.run_tap(layer, false, Some(once)).await.map(drop),
            LayerAct::DoubleTap => self.double_tap_on(layer, once).await,
            LayerAct::LongPress(args) => self.long_press_on(args, layer, once).await,
        };
        // a skipped layer has no code, and "in two places" is told by its code
        if let Err(RunError::Sdk(e)) = done.as_ref()
            && ocr
            && e.code == FailureCode::Ambiguous
        {
            return done.map(|()| RunStepReport::Ok);
        }
        self.touched_or_skipped(act.verb(), layer, true, done).await
    }

    /// `act` on a chain's last point.
    async fn act_at(&self, act: LayerAct<'_>, nx: f64, ny: f64) -> Result<(), ExpectationFailure> {
        match act {
            LayerAct::Tap => self.app.tap_at_coord(nx, ny).await.map(drop),
            LayerAct::DoubleTap => self.app.double_tap_at_coord(nx, ny).await.map(drop),
            LayerAct::LongPress(args) => self
                .app
                .long_press_at_coord(nx, ny, args.duration_ms)
                .await
                .map(drop),
        }
    }
}

/// One pass over a chain's layers in a flow: each layer is looked at once.
struct TapPass<'r, 'a, A: AppLike + ?Sized> {
    runner: &'r mut Adapter<'a, A>,
    act: LayerAct<'r>,
    layers: &'r [Selector],
    trace: Vec<String>,
    /// why each layer was not touched in this pass
    untouched: Vec<crate::UntouchedTarget>,
    /// a layer this pass looked for on a screen that did not hold the app
    unread: Option<ExpectationFailure>,
    /// The first `ocrText` layer the pass read in more than one place: it
    /// names no place to touch, and a later layer may.
    several: Option<(usize, ExpectationFailure)>,
}

impl<A: AppLike + ?Sized> TapPass<'_, '_, A> {
    fn missed(&mut self, layer: usize, said: &str, why: &str) {
        self.trace.push(format!(
            "fallback[{layer}] {said} MISS: {}",
            fallback_report::layer_miss(why)
        ));
    }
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
        self.untouched.clear();
        self.unread = None;
        self.several = None;
        for (i, layer) in self.layers.iter().enumerate() {
            let said = smix_sdk::describe_selector(layer);
            let ocr = matches!(layer, Selector::OcrText { .. });
            match Box::pin(self.runner.act_on(self.act, layer)).await {
                Ok(RunStepReport::Ok) => {
                    return Ok(Some(chain::Hit {
                        layer: i,
                        selector: said,
                        pass,
                    }));
                }
                Ok(RunStepReport::Skipped {
                    reason, untouched, ..
                }) => {
                    self.missed(i, &said, &reason);
                    self.untouched.extend(untouched);
                }
                // nothing is known of this layer, and another may be there
                Err(RunError::Sdk(e)) if e.read_no_app() => {
                    self.trace
                        .push(format!("fallback[{i}] {said} not read: {}", e.message));
                    self.unread.get_or_insert(e);
                }
                // a layer under something is not there for this pass
                Err(RunError::Sdk(e)) if e.code == FailureCode::NotVisible => {
                    self.trace.push(format!(
                        "fallback[{i}] {said} MISS: covered ({})",
                        fallback_report::layer_miss(&e.message)
                    ))
                }
                Err(RunError::Sdk(e)) if ocr && e.code == FailureCode::Ambiguous => {
                    self.missed(i, &said, &e.message);
                    self.several.get_or_insert((i, e));
                }
                Err(failure) => return Err(chain::LayerFailed { layer: i, failure }),
                Ok(
                    RunStepReport::Set(_)
                    | RunStepReport::Typed(_)
                    | RunStepReport::Read(_)
                    | RunStepReport::ExpandedSubflow { .. },
                ) => self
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
    verb: &str,
    selector: &Selector,
    optional: bool,
    bound: Duration,
    (passes, spent): (u32, Duration),
    trace: &[String],
    untouched: Vec<crate::UntouchedTarget>,
) -> Result<RunStepReport, RunError> {
    let layers = trace.len();
    let took = format!(
        "{} ({})",
        fallback_report::chain_took(spent, passes),
        smix_sdk::target_looked::for_how_long(bound)
    );
    if optional {
        return Ok(RunStepReport::Skipped {
            reason: format!(
                "optional {verb} fallback chain: all {layers} layers missed in {took}; trace=[{}]",
                trace.join("; ")
            ),
            typed: None,
            untouched,
        });
    }
    Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("{verb} fallback chain: all {layers} layers missed in {took}"),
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

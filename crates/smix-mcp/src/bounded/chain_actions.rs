//! Walking whole passes over the layers of a fallback chain.

use super::{ChainSeen, ChainTapped, Failed};
use crate::{chain_look, ocr_locales_of, ocr_text_of, point_of};
use async_trait::async_trait;
use smix_driver::absence;
use smix_driver::chain::{self, Hit, LayerFailed};
use smix_driver::ocr::one_place;
use smix_sdk::{
    ActOutcome, ActVerdict, App, CapturedAfterTap, ExpectationFailure, Selector, target_looked,
};
use smix_selector::describe_selector;
use std::time::Duration;

/// One pass of a tap over a chain's layers: each layer is looked at once.
struct TapPass<'a> {
    app: &'a App,
    layers: &'a [Selector],
    unread: Unread,
    /// The first `ocrText` layer the pass read in more than one place: it
    /// names no place to touch, and a later layer may.
    several: Option<LayerFailed<ExpectationFailure>>,
}

/// The first layer this pass looked for on a screen that did not hold the
/// app: nothing is known of it, and a later pass may read it.
type Unread = Option<(usize, ExpectationFailure)>;

#[async_trait]
impl chain::Pass for TapPass<'_> {
    type Hit = (Hit, Option<ActVerdict>);
    type Failure = ExpectationFailure;

    async fn look(&mut self, pass: u32) -> Result<Option<Self::Hit>, LayerFailed<Self::Failure>> {
        self.unread = None;
        self.several = None;
        for (i, layer) in self.layers.iter().enumerate() {
            let failed = |failure| LayerFailed { layer: i, failure };
            let tapped = match ocr_text_of(layer) {
                Some(needle) => {
                    let read = self
                        .app
                        .find_by_text_ocr(needle, ocr_locales_of(layer))
                        .await
                        .map_err(failed)?;
                    match one_place(read, needle) {
                        Ok(Some(frame)) => {
                            self.app
                                .tap_at_coord(frame.mid_x(), frame.mid_y())
                                .await
                                .map_err(failed)?;
                            Some(None)
                        }
                        Ok(None) => None,
                        Err(several) => {
                            self.several.get_or_insert(failed(several));
                            None
                        }
                    }
                }
                None => match self.app.tap(layer, Duration::ZERO).await {
                    Ok(outcome) => Some(Some(outcome.verdict)),
                    Err(e) if e.code.ends_a_look() => None,
                    Err(e) if e.read_no_app() => {
                        self.unread.get_or_insert((i, e));
                        None
                    }
                    Err(e) => return Err(failed(e)),
                },
            };
            if let Some(verdict) = tapped {
                let hit = Hit {
                    layer: i,
                    selector: describe_selector(layer),
                    pass,
                };
                return Ok(Some((hit, verdict)));
            }
        }
        Ok(None)
    }
}

/// Tap the first layer of `chain` that is there within `bound` (zero: one
/// pass); a trailing point is touched only when the bound is spent with no
/// other layer there, and at once when it is the only layer.
pub async fn tap_chain(
    app: &App,
    chain: &[Selector],
    bound: Duration,
) -> Result<ChainTapped, Failed> {
    let (layers, last) = chain::layers_and_last_resort(chain);
    let mut pass = TapPass {
        app,
        layers,
        unread: None,
        several: None,
    };
    let walked = if layers.is_empty() {
        chain::Walked {
            hit: None,
            passes: 1,
            spent: Duration::ZERO,
        }
    } else {
        chain::walked(bound, &mut pass)
            .await
            .map_err(|s| Failed::chain_failed(s.failure, chain, s.layer, s.pass))?
    };
    match (walked.hit, last) {
        (Some((hit, verdict)), _) => Ok(ChainTapped {
            hit,
            verdict,
            spent: walked.spent,
        }),
        (None, Some((i, (nx, ny)))) => match app.tap_at_coord(nx, ny).await {
            Ok(_) => Ok(ChainTapped {
                hit: Hit {
                    layer: i,
                    selector: describe_selector(&chain[i]),
                    pass: walked.passes,
                },
                verdict: None,
                spent: walked.spent,
            }),
            Err(e) => Err(Failed::chain_failed(e, chain, i, walked.passes)),
        },
        (None, None) => Err(match (pass.unread, pass.several) {
            // not there in what was read, and not all was read
            (Some((i, e)), _) => Failed::chain_failed(e, chain, i, walked.passes),
            // a layer that is there twice was not missed
            (None, Some(s)) => Failed::chain_failed(s.failure, chain, s.layer, walked.passes),
            (None, None) => Failed::chain_missed(chain.len(), bound, walked.passes, walked.spent),
        }),
    }
}

/// One pass of a look over a chain's layers.
struct SeePass<'a> {
    app: &'a App,
    layers: &'a [Selector],
}

#[async_trait]
impl chain::Pass for SeePass<'_> {
    type Hit = Hit;
    type Failure = ExpectationFailure;

    async fn look(&mut self, pass: u32) -> Result<Option<Hit>, LayerFailed<ExpectationFailure>> {
        let seen = chain_look::first_visible_layer(self.app, self.layers).await?;
        Ok(seen.map(|i| Hit {
            layer: i,
            selector: describe_selector(&self.layers[i]),
            pass,
        }))
    }
}

/// The first layer of the chain that is visible within `bound` (zero: one
/// pass). No point layer is given to it.
pub async fn see_chain(
    app: &App,
    layers: &[Selector],
    bound: Duration,
) -> Result<ChainSeen, Failed> {
    let walked = chain::walked(bound, &mut SeePass { app, layers })
        .await
        .map_err(|s| Failed::chain_failed(s.failure, layers, s.layer, s.pass))?;
    match walked.hit {
        Some(hit) => Ok(ChainSeen {
            hit,
            spent: walked.spent,
        }),
        None => Err(Failed::chain_missed(
            layers.len(),
            bound,
            walked.passes,
            walked.spent,
        )),
    }
}

pub(super) async fn capture_chain(
    app: &App,
    layers: &[Selector],
    bound: Duration,
) -> Result<(ActOutcome, CapturedAfterTap, Option<ChainSeen>), Failed> {
    let mut pass = ThenCapture {
        app,
        layers,
        unread: None,
    };
    let walked =
        chain::walked(bound, &mut pass)
            .await
            .map_err(|stopped| match stopped.failure {
                Halt::Refused(failed) => failed,
                Halt::Sdk(e) => Failed::chain_failed(*e, layers, stopped.layer, stopped.pass),
            })?;
    match walked.hit {
        Some((hit, outcome, captured)) => Ok((
            outcome,
            captured,
            Some(ChainSeen {
                hit,
                spent: walked.spent,
            }),
        )),
        None => Err(match pass.unread {
            Some((i, e)) => Failed::chain_failed(e, layers, i, walked.passes),
            None => Failed::chain_missed(layers.len(), bound, walked.passes, walked.spent),
        }),
    }
}

/// Neither a point nor an ocrText resolves to an element in the tree, and
/// smix_tap_then_screenshot reports where the touch landed, so it refuses
/// them by name rather than reporting a landing it did not observe.
pub(super) fn not_resolvable() -> Failed {
    Failed::refused(
        "smix_tap_then_screenshot needs a selector the tree can \
         resolve, and this one is a point or an ocrText hit. Both \
         are dispatched without resolving a target, so there would \
         be nothing to say about where the touch landed — use \
         smix_tap followed by smix_screenshot if that is what you \
         want.",
    )
}

/// What ends a walk of smix_tap_then_screenshot's chain early: a layer it
/// refuses, or a failure of the tap.
enum Halt {
    Refused(Failed),
    // boxed: a failure is far larger than a refusal
    Sdk(Box<ExpectationFailure>),
}

/// One pass over the chain: the first layer the tree has is tapped and
/// framed in one call; a point, or an ocrText that is on screen, is refused.
struct ThenCapture<'a> {
    app: &'a App,
    layers: &'a [Selector],
    unread: Unread,
}

#[async_trait]
impl chain::Pass for ThenCapture<'_> {
    type Hit = (Hit, ActOutcome, CapturedAfterTap);
    type Failure = Halt;

    async fn look(&mut self, pass: u32) -> Result<Option<Self::Hit>, LayerFailed<Halt>> {
        self.unread = None;
        for (i, layer) in self.layers.iter().enumerate() {
            let halt = |failure| LayerFailed { layer: i, failure };
            if point_of(layer).is_some() {
                return Err(halt(Halt::Refused(not_resolvable())));
            }
            if let Some(needle) = ocr_text_of(layer) {
                match self
                    .app
                    .find_by_text_ocr(needle, ocr_locales_of(layer))
                    .await
                {
                    Ok(read) if read.is_seen() => {
                        return Err(halt(Halt::Refused(not_resolvable())));
                    }
                    Ok(_) => continue,
                    Err(e) => return Err(halt(Halt::Sdk(Box::new(e)))),
                }
            }
            match self.app.tap_then_capture(layer, Duration::ZERO).await {
                Ok((outcome, captured)) => {
                    let hit = Hit {
                        layer: i,
                        selector: smix_selector::describe_selector(layer),
                        pass,
                    };
                    return Ok(Some((hit, outcome, captured)));
                }
                Err(e) if e.code.ends_a_look() => {}
                Err(e) if e.read_no_app() => {
                    self.unread.get_or_insert((i, e));
                }
                Err(e) => return Err(halt(Halt::Sdk(Box::new(e)))),
            }
        }
        Ok(None)
    }
}

pub(super) async fn wait_for_absence(
    app: &App,
    sel: &Selector,
    layers: &[Selector],
    bound: Duration,
) -> Result<(), Failed> {
    let start = std::time::Instant::now();
    match absence::wait_with(sel, bound, || chain_look::pass(app, layers)).await {
        Ok(_) => Ok(()),
        Err(e) if e.code == smix_sdk::FailureCode::AssertionFailed => Err(Failed {
            code: rmcp::model::ErrorCode::INTERNAL_ERROR,
            said: format!(
                "expect.toNotBeVisible: element is visible — {} ({})",
                describe_selector(sel),
                target_looked::for_how_long(bound),
            ),
            looked: Some(target_looked::fields(bound, start.elapsed())),
            chain: None,
            typed: None,
        }),
        Err(e) => Err(Failed::of(e)),
    }
}

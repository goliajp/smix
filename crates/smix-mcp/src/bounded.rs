//! A `fallback` chain walked within one bound by the tools that tap or see
//! one, and what a tool that did not act says.

use crate::chain_look;
use crate::{ocr_locales_of, ocr_text_of};
use async_trait::async_trait;
use rmcp::ErrorData as McpError;
use smix_driver::chain::{self, Ended, Hit, LayerFailed};
use smix_sdk::{ActVerdict, App, ExpectationFailure, Selector, target_looked};
use smix_selector::describe_selector;
use std::time::Duration;

/// A chain's layer that was tapped, and how long the chain was walked.
#[derive(Debug)]
pub struct ChainTapped {
    /// Which layer, its selector, and the pass.
    pub hit: Hit,
    /// Whether the touch landed on the element, for a layer the tree
    /// resolved; `None` for a point or an OCR hit, which have nothing to
    /// compare the touch with.
    pub verdict: Option<ActVerdict>,
    /// How long the chain was walked.
    pub spent: Duration,
}

/// A chain's layer that was seen, and how long the chain was walked.
#[derive(Debug)]
pub struct ChainSeen {
    /// Which layer, its selector, and the pass.
    pub hit: Hit,
    /// How long the chain was walked.
    pub spent: Duration,
}

/// What a tool that did not act says.
#[derive(Debug)]
pub struct Failed {
    /// The error's message.
    pub said: String,
    /// `lookedMs` / `lookedOnce`, when the failure is that the target was not
    /// there.
    pub looked: Option<serde_json::Map<String, serde_json::Value>>,
    /// How the chain ended, when the selector was a chain and it did not hit:
    /// `Some(Ended::Missed { .. })` when no layer was there,
    /// `Some(Ended::Failed { .. })` when a layer's failure ended the walk.
    pub chain: Option<Ended>,
}

impl Failed {
    /// A chain no layer of which was there.
    pub fn chain_missed(layers: usize, bound: Duration, passes: u32, spent: Duration) -> Failed {
        Failed {
            said: format!(
                "all {layers} fallback layers missed ({})",
                target_looked::for_how_long(bound)
            ),
            looked: Some(target_looked::fields(bound, spent)),
            chain: Some(Ended::Missed { passes }),
        }
    }

    /// A chain a layer's failure ended: the failure's own words, and the
    /// layer it ended on.
    pub fn chain_failed(
        e: ExpectationFailure,
        layers: &[Selector],
        layer: usize,
        pass: u32,
    ) -> Failed {
        Failed {
            said: e.to_prompt(),
            looked: None,
            chain: Some(Ended::Failed {
                layer,
                selector: describe_selector(&layers[layer]),
                pass,
            }),
        }
    }

    /// A failure of the SDK outside a chain.
    pub fn of(e: ExpectationFailure) -> Failed {
        Failed {
            said: e.to_prompt(),
            looked: None,
            chain: None,
        }
    }

    /// The error's `data`: one object holding `looked`'s fields and the
    /// chain's end; `None` when there is neither.
    pub fn data(&self) -> Option<serde_json::Value> {
        if self.looked.is_none() && self.chain.is_none() {
            return None;
        }
        let mut data = self.looked.clone().unwrap_or_default();
        data.extend(self.chain.iter().flat_map(Ended::fields));
        Some(serde_json::Value::Object(data))
    }

    /// The error a tool answers with.
    pub fn into_error(self) -> McpError {
        let data = self.data();
        McpError::internal_error(self.said, data)
    }
}

/// One pass of a tap over a chain's layers: each layer is looked at once.
struct TapPass<'a> {
    app: &'a App,
    layers: &'a [Selector],
}

#[async_trait]
impl chain::Pass for TapPass<'_> {
    type Hit = (Hit, Option<ActVerdict>);
    type Failure = ExpectationFailure;

    async fn look(&mut self, pass: u32) -> Result<Option<Self::Hit>, LayerFailed<Self::Failure>> {
        for (i, layer) in self.layers.iter().enumerate() {
            let failed = |failure| LayerFailed { layer: i, failure };
            let tapped = match ocr_text_of(layer) {
                Some(needle) => {
                    match self
                        .app
                        .find_by_text_ocr(needle, ocr_locales_of(layer))
                        .await
                        .map_err(failed)?
                    {
                        Some(frame) => {
                            self.app
                                .tap_at_coord(frame.mid_x(), frame.mid_y())
                                .await
                                .map_err(failed)?;
                            Some(None)
                        }
                        None => None,
                    }
                }
                None => match self.app.tap(layer, Duration::ZERO).await {
                    Ok(outcome) => Some(Some(outcome.verdict)),
                    Err(e) if e.code.ends_a_look() => None,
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
    let walked = if layers.is_empty() {
        chain::Walked {
            hit: None,
            passes: 1,
            spent: Duration::ZERO,
        }
    } else {
        chain::walked(bound, &mut TapPass { app, layers })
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
        (None, None) => Err(Failed::chain_missed(
            chain.len(),
            bound,
            walked.passes,
            walked.spent,
        )),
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

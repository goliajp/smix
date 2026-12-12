//! How a `fallback:` chain is walked, and how every surface says where it
//! ended.
//!
//! One bound covers the whole chain. Each pass looks at every layer once, in
//! order, and the first layer that is there wins: when two layers are there
//! at the same look the earlier one wins; the earlier one gets no more time
//! than the later one. A trailing point is not looked for; it is the last
//! resort, touched only when the bound is spent and no other layer was there.

use crate::TargetLook;
use crate::poll::Budget;
use async_trait::async_trait;
use serde_json::{Map, Value};
use smix_selector::Selector;
use std::time::Duration;

/// One look at every layer of a chain, in order.
#[async_trait]
pub trait Pass: Send {
    /// What a layer that was there gives back.
    type Hit: Send;
    /// Why a layer failed in a way that is not "not there".
    type Failure: Send;
    /// `pass` counts from 1. `Some` when a layer was there (and, for a tap,
    /// was touched). `Err` when a layer failed in a way that is not "not
    /// there"; it names that layer.
    async fn look(&mut self, pass: u32) -> Result<Option<Self::Hit>, LayerFailed<Self::Failure>>;
}

/// A layer that failed while it was looked at: its index in the chain and the
/// failure.
#[derive(Debug)]
pub struct LayerFailed<F> {
    /// The layer's index in the chain.
    pub layer: usize,
    /// What went wrong.
    pub failure: F,
}

/// How a walk ended when no pass failed.
#[derive(Debug)]
pub struct Walked<H> {
    /// The layer that was there, if one was.
    pub hit: Option<H>,
    /// How many passes were walked.
    pub passes: u32,
    /// How long the walk took.
    pub spent: Duration,
}

/// A walk a layer's failure ended: the layer, the pass it was on (from 1), the
/// time spent, the failure.
#[derive(Debug)]
pub struct Stopped<F> {
    /// The layer that failed.
    pub layer: usize,
    /// The pass it failed on.
    pub pass: u32,
    /// How long the walk took.
    pub spent: Duration,
    /// What went wrong.
    pub failure: F,
}

/// Run `pass.look` until a layer answers or `bound` is spent; zero is one
/// pass. A pass that fails ends the walk.
pub async fn walked<P: Pass + ?Sized>(
    bound: Duration,
    pass: &mut P,
) -> Result<Walked<P::Hit>, Stopped<P::Failure>> {
    let budget = Budget::new(bound);
    let mut passes = 0;
    loop {
        passes += 1;
        let look = budget.look();
        match pass.look(passes).await {
            Ok(Some(hit)) => {
                return Ok(Walked {
                    hit: Some(hit),
                    passes,
                    spent: budget.elapsed(),
                });
            }
            Ok(None) => {}
            Err(LayerFailed { layer, failure }) => {
                return Err(Stopped {
                    layer,
                    pass: passes,
                    spent: budget.elapsed(),
                    failure,
                });
            }
        }
        if budget.spent_by(look) {
            return Ok(Walked {
                hit: None,
                passes,
                spent: budget.elapsed(),
            });
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// How long a chain is walked when its caller does not say.
#[must_use]
pub fn usual() -> Duration {
    TargetLook::usual()
}

/// A trailing point kept as a chain's last resort: its index in the chain and
/// where it is (`nx`, `ny`).
pub type LastResort = (usize, (f64, f64));

/// The layers that are looked for, and the point kept as the last resort (a
/// trailing `Selector::Point`, with its index).
#[must_use]
pub fn layers_and_last_resort(chain: &[Selector]) -> (&[Selector], Option<LastResort>) {
    match chain.split_last() {
        Some((Selector::Point { nx, ny }, layers)) => (layers, Some((layers.len(), (*nx, *ny)))),
        _ => (chain, None),
    }
}

/// The one name every surface uses for how a chain ended.
pub const FIELD: &str = "chainHit";

/// Which layer answered: its index in the chain (the `i` of `fallback[i]`),
/// the selector as `smix_selector::describe_selector` says it, and the pass
/// (from 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// The layer's index in the chain.
    pub layer: usize,
    /// The layer's selector, described.
    pub selector: String,
    /// The pass it was there on, from 1.
    pub pass: u32,
}

impl Hit {
    /// `fallback[1] { id="b" }, pass 3`
    #[must_use]
    pub fn said(&self) -> String {
        format!(
            "fallback[{}] {}, pass {}",
            self.layer, self.selector, self.pass
        )
    }
}

/// How one walk of a chain ended: a layer answered; none did after `passes`
/// passes; or a layer failed in a way that is not "not there" (a runner error,
/// a tap that missed its target, the last-resort touch failing).
#[derive(Clone, Debug, PartialEq)]
pub enum Ended {
    /// A layer was there.
    Hit(Hit),
    /// No layer was there after `passes` passes.
    Missed {
        /// How many passes were walked.
        passes: u32,
    },
    /// `layer` and `selector` are the layer the walk ended on, `pass` the
    /// pass it was on.
    Failed {
        /// The layer's index in the chain.
        layer: usize,
        /// The layer's selector, described.
        selector: String,
        /// The pass it failed on, from 1.
        pass: u32,
    },
}

impl Ended {
    /// `"hit"`, `"missed"` or `"failed"`: the three values of an item's
    /// `outcome`.
    #[must_use]
    pub fn outcome(&self) -> &'static str {
        match self {
            Ended::Hit(_) => "hit",
            Ended::Missed { .. } => "missed",
            Ended::Failed { .. } => "failed",
        }
    }

    /// Under the name: `{"chainHit": {"layer", "selector", "pass",
    /// "outcome"}}`, `layer` and `selector` null for a miss.
    #[must_use]
    pub fn fields(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert(FIELD.into(), Value::Object(self.item()));
        map
    }

    /// What a console line says.
    #[must_use]
    pub fn line(&self) -> String {
        let said = match self {
            Ended::Hit(hit) => hit.said(),
            Ended::Missed { passes: 1 } => "no layer after 1 pass".to_string(),
            Ended::Missed { passes } => format!("no layer after {passes} passes"),
            Ended::Failed {
                layer,
                selector,
                pass,
            } => format!("failed at fallback[{layer}] {selector}, pass {pass}"),
        };
        format!("{FIELD}: {said}")
    }

    fn item(&self) -> Map<String, Value> {
        let (layer, selector, pass) = match self {
            Ended::Hit(hit) => (
                Value::from(hit.layer),
                Value::from(hit.selector.clone()),
                hit.pass,
            ),
            Ended::Missed { passes } => (Value::Null, Value::Null, *passes),
            Ended::Failed {
                layer,
                selector,
                pass,
            } => (Value::from(*layer), Value::from(selector.clone()), *pass),
        };
        let mut map = Map::new();
        map.insert("layer".into(), layer);
        map.insert("selector".into(), selector);
        map.insert("pass".into(), Value::from(pass));
        map.insert("outcome".into(), Value::from(self.outcome()));
        map
    }
}

/// A run's chains under the name, in the order they were walked, every end;
/// an empty list when no step walked a chain.
#[must_use]
pub fn listed(ended: &[(usize, Ended)]) -> Map<String, Value> {
    let items = ended
        .iter()
        .map(|(step, e)| {
            let mut item = Map::new();
            item.insert("step".into(), Value::from(*step));
            item.extend(e.item());
            Value::Object(item)
        })
        .collect();
    let mut map = Map::new();
    map.insert(FIELD.into(), Value::Array(items));
    map
}

#[cfg(test)]
mod tests;

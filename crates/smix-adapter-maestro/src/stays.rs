//! What `stays` and `extendedWaitUntil: { shown }` ask of the screen: a
//! condition on one element, which a single reading of the screen either
//! meets or breaks.
//!
//! `shown` is how much of the element is on screen, as a fraction of its
//! frame's area (see [`smix_screen::shown_fraction`]): a control that
//! slides half past the edge stays visible the whole time, so `visible`
//! cannot tell its two places apart, and this can.

use serde::{Deserialize, Serialize};
use smix_selector::Selector;

use crate::Step;

/// A bound on how much of an element shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShownBound {
    /// At least this fraction of it is on screen.
    AtLeast(f64),
    /// Less than this fraction of it is.
    Below(f64),
}

impl ShownBound {
    /// Whether `fraction` meets the bound.
    #[must_use]
    pub fn met_by(self, fraction: f64) -> bool {
        match self {
            Self::AtLeast(f) => fraction >= f,
            Self::Below(f) => fraction < f,
        }
    }

    /// How it is said: `at least 0.9`, `below 0.7`.
    #[must_use]
    pub fn describe(self) -> String {
        match self {
            Self::AtLeast(f) => format!("at least {f}"),
            Self::Below(f) => format!("below {f}"),
        }
    }
}

/// `shown: { <selector>, atLeast | below: <fraction> }`. An element that
/// is not in the tree meets neither bound: the question is about an
/// element that is there, and a screen still loading must not pass for
/// one on which it slid away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    /// The element.
    pub selector: Selector,
    /// How much of it must show.
    pub bound: ShownBound,
}

/// What a `stays` step holds to: the element is on screen, is not, or
/// shows within a bound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Condition {
    /// `visible: <selector>`, as `assertVisible` asks it.
    Visible(Selector),
    /// `notVisible: <selector>`, as `assertNotVisible` asks it.
    NotVisible(Selector),
    /// `shown: { <selector>, atLeast | below }`.
    Shown(Shown),
}

impl Condition {
    /// The element the condition is about.
    #[must_use]
    pub fn selector(&self) -> &Selector {
        match self {
            Self::Visible(s) | Self::NotVisible(s) => s,
            Self::Shown(s) => &s.selector,
        }
    }

    /// Its key in yaml.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Visible(_) => "visible",
            Self::NotVisible(_) => "notVisible",
            Self::Shown(_) => "shown",
        }
    }
}

/// How long a `stays` step watches: for a length of time, or while some
/// steps run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Span {
    /// `for: 3s`.
    For(u64),
    /// `during: [<steps>]`.
    During(Vec<Step>),
}

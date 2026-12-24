//! Actions and assertions that use the caller's lookup bound.

use crate::timeout::Look;
use crate::{chain_of, ocr_locales_of, ocr_text_of, point_of};
use rmcp::{ErrorData as McpError, model::ErrorCode};
use smix_driver::chain::{Ended, Hit};
use smix_input::{Drag, SwipeDirection};
use smix_sdk::{
    ActOutcome, ActVerdict, App, CapturedAfterTap, ExpectationFailure, FailureCode, ScreenAtTouch,
    ScrollUntil, Selector, target_looked,
};
use smix_selector::describe_selector;
use std::time::{Duration, Instant};

mod chain_actions;
mod fill;
pub use chain_actions::{see_chain, tap_chain};
pub use fill::fill;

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
    code: ErrorCode,
    /// The error's message.
    pub said: String,
    /// `lookedMs` / `lookedOnce`, when the failure is that the target was not
    /// there.
    pub looked: Option<serde_json::Map<String, serde_json::Value>>,
    /// How the chain ended, when the selector was a chain and it did not hit:
    /// `Some(Ended::Missed { .. })` when no layer was there,
    /// `Some(Ended::Failed { .. })` when a layer's failure ended the walk.
    pub chain: Option<Ended>,
    typed: Option<serde_json::Map<String, serde_json::Value>>,
}

impl Failed {
    /// A chain no layer of which was there.
    pub fn chain_missed(layers: usize, bound: Duration, passes: u32, spent: Duration) -> Failed {
        Failed {
            code: ErrorCode::INTERNAL_ERROR,
            said: format!(
                "all {layers} fallback layers missed ({})",
                target_looked::for_how_long(bound)
            ),
            looked: Some(target_looked::fields(bound, spent)),
            typed: None,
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
            code: ErrorCode::INTERNAL_ERROR,
            said: e.to_prompt(),
            looked: None,
            typed: None,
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
            code: ErrorCode::INTERNAL_ERROR,
            said: e.to_prompt(),
            looked: None,
            chain: None,
            typed: None,
        }
    }

    fn refused(said: &str) -> Failed {
        Failed {
            code: ErrorCode::INVALID_PARAMS,
            said: said.to_owned(),
            looked: None,
            chain: None,
            typed: None,
        }
    }

    /// Report how long an element lookup took if it ended without a target.
    pub fn not_there(e: ExpectationFailure, bound: Duration, spent: Duration) -> Failed {
        let (e, looked) = target_looked::not_there(e, bound, spent);
        Failed {
            looked,
            ..Failed::of(e)
        }
    }

    /// The error's `data`: one object holding `looked`'s fields and the
    /// chain's end or the reading of a fill; `None` without any of these.
    pub fn data(&self) -> Option<serde_json::Value> {
        if self.looked.is_none() && self.chain.is_none() && self.typed.is_none() {
            return None;
        }
        let mut data = self.typed.clone().unwrap_or_default();
        data.extend(self.looked.clone().into_iter().flatten());
        data.extend(self.chain.iter().flat_map(Ended::fields));
        Some(serde_json::Value::Object(data))
    }

    /// The error a tool answers with.
    pub fn into_error(self) -> McpError {
        let data = self.data();
        McpError::new(self.code, self.said, data)
    }
}

/// What a tap hit, with the reporting information for that kind of tap.
#[derive(Debug)]
pub enum Tapped {
    /// One target, including how the screen settled before a point tap.
    One(ActOutcome, Option<ScreenAtTouch>),
    /// The first layer of a fallback chain to be tapped.
    Chain(ChainTapped),
}

/// Tap a target found within the caller's bound.
pub async fn tap(app: &App, sel: &Selector, look: Look) -> Result<Tapped, Failed> {
    let bound = look.bound();
    if let Some(layers) = chain_of(sel) {
        return tap_chain(app, &layers, bound).await.map(Tapped::Chain);
    }
    let start = Instant::now();
    let (outcome, screen) = match (point_of(sel), ocr_text_of(sel)) {
        (Some((nx, ny)), _) => {
            let screen = app.tap_at_coord(nx, ny).await.map_err(Failed::of)?;
            (Ok(ActOutcome::unjudged()), Some(screen))
        }
        (None, Some(needle)) => (
            app.tap_by_text_ocr(needle, ocr_locales_of(sel), bound)
                .await
                .map(|()| ActOutcome::unjudged()),
            None,
        ),
        (None, None) => (app.tap(sel, bound).await, None),
    };
    let outcome = outcome.map_err(|e| Failed::not_there(e, bound, start.elapsed()))?;
    Ok(Tapped::One(outcome, screen))
}

/// Tap within the bound and then capture the resulting screen.
pub async fn tap_then_screenshot(
    app: &App,
    sel: &Selector,
    look: Look,
) -> Result<(ActOutcome, CapturedAfterTap, Option<ChainSeen>), Failed> {
    let bound = look.bound();
    if let Some(layers) = chain_of(sel) {
        return chain_actions::capture_chain(app, &layers, bound).await;
    }
    if point_of(sel).is_some() || ocr_text_of(sel).is_some() {
        return Err(chain_actions::not_resolvable());
    }
    let start = Instant::now();
    app.tap_then_capture(sel, bound)
        .await
        .map(|(outcome, captured)| (outcome, captured, None))
        .map_err(|e| Failed::not_there(e, bound, start.elapsed()))
}

/// Wait until a selector is visible. For a chain, include the first layer seen.
pub async fn assert_visible(
    app: &App,
    sel: &Selector,
    look: Look,
) -> Result<Option<ChainSeen>, Failed> {
    let bound = look.bound();
    if let Some(layers) = chain_of(sel) {
        return see_chain(app, &layers, bound).await.map(Some);
    }
    let start = Instant::now();
    app.assert_visible(sel, bound)
        .await
        .map(|()| None)
        .map_err(|e| Failed::not_there(e, bound, start.elapsed()))
}

/// Wait until no target named by the selector is visible.
pub async fn assert_not_visible(app: &App, sel: &Selector, look: Look) -> Result<(), Failed> {
    let bound = look.bound();
    if let Some(layers) = chain_of(sel) {
        return chain_actions::wait_for_absence(app, sel, &layers, bound).await;
    }
    if ocr_text_of(sel).is_some() {
        return chain_actions::wait_for_absence(app, sel, std::slice::from_ref(sel), bound).await;
    }
    let start = Instant::now();
    app.assert_not_visible(sel, bound).await.map_err(|e| {
        let looked = (e.code == FailureCode::AssertionFailed)
            .then(|| target_looked::fields(bound, start.elapsed()));
        Failed {
            looked,
            ..Failed::of(e)
        }
    })
}

/// Pass the resolved bound to the driver's scroll loop.
pub fn until_of(look: Look) -> ScrollUntil {
    ScrollUntil {
        timeout: look.bound(),
        ..ScrollUntil::default()
    }
}

/// Scroll and look for the target within one bound.
pub async fn scroll(
    app: &App,
    sel: &Selector,
    dir: SwipeDirection,
    look: Look,
) -> Result<(), Failed> {
    app.scroll(sel, dir, &until_of(look))
        .await
        .map_err(Failed::of)
}

/// Whether a long press or a double tap named an element the tree can resolve.
pub enum Pressed {
    /// The target was an element in the tree.
    Element,
    /// The target resolved to a coordinate.
    Point,
}

/// Long press a point or a target found within the bound.
pub async fn long_press(app: &App, sel: &Selector, ms: u64, look: Look) -> Result<Pressed, Failed> {
    let bound = look.bound();
    let start = Instant::now();
    let failed = |e| Failed::not_there(e, bound, start.elapsed());
    let point = if ocr_text_of(sel).is_some() {
        Some(app.locate(sel, bound).await.map_err(failed)?)
    } else {
        point_of(sel)
    };
    if let Some((nx, ny)) = point {
        app.long_press_at_coord(nx, ny, ms)
            .await
            .map_err(Failed::of)?;
        return Ok(Pressed::Point);
    }
    app.long_press(sel, Duration::from_millis(ms), bound)
        .await
        .map_err(failed)?;
    Ok(Pressed::Element)
}

/// Double tap a point or a target found within the bound.
pub async fn double_tap(app: &App, sel: &Selector, look: Look) -> Result<Pressed, Failed> {
    let bound = look.bound();
    let start = Instant::now();
    let failed = |e| Failed::not_there(e, bound, start.elapsed());
    let point = if ocr_text_of(sel).is_some() {
        Some(app.locate(sel, bound).await.map_err(failed)?)
    } else {
        point_of(sel)
    };
    if let Some((nx, ny)) = point {
        app.double_tap_at_coord(nx, ny).await.map_err(Failed::of)?;
        return Ok(Pressed::Point);
    }
    app.double_tap(sel, bound).await.map_err(failed)?;
    Ok(Pressed::Element)
}

/// Find both ends within one bound and drag between them.
pub async fn drag(
    app: &App,
    from: &Selector,
    to: &Selector,
    timing: (u64, u64, u64),
    look: Look,
) -> Result<Drag, Failed> {
    let (hold_ms, duration_ms, release_ms) = timing;
    let bound = look.bound();
    let start = Instant::now();
    app.drag_between(from, to, hold_ms, duration_ms, release_ms, bound)
        .await
        .map_err(|e| Failed::not_there(e, bound, start.elapsed()))
}

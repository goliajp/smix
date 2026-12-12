//! Waiting for a tap's target to stop moving.
//!
//! The point to touch is computed from one reading of the tree, and on a
//! screen still coming in that reading is out of date by the time the
//! touch lands: a Compose field found and tapped during its screen's
//! entrance took the touch in its container (`TAP_MISSED`, 2026-09-26).
//!
//! maestro re-reads the element every 100 ms until two consecutive
//! readings give the same bounds, for up to 3 s, and then taps the last
//! position it saw (`Maestro.refreshElementUntilStable`,
//! `ELEMENT_STABILITY_POLL_INTERVAL_MS` / `ELEMENT_STABILITY_TIMEOUT_MS`).
//! The wait here is the same; the ending is not: a target still moving at
//! the limit is a failure that says so, because a touch aimed where the
//! target was is the miss the wait exists to prevent.
//!
//! Host side, so both platforms' taps — and double-tap and long-press,
//! which aim through the same resolve — go through one copy.

use crate::HitElement;
use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use std::future::Future;
use std::time::Duration;

/// An element's `(x, y, w, h)` as the tree reports it.
pub type Frame = (f64, f64, f64, f64);

/// Where a touch goes: the normalised point, and the element it is aimed at.
pub type Aim = (f64, f64, Option<HitElement>);

/// One re-reading of the tree: where the target is, or that it is not
/// there — with the failure the caller would report for an element that
/// cannot be found on that screen, so a target that goes away is reported
/// the way any other missing element is.
pub enum Reading {
    At(Aim),
    Gone(Box<ExpectationFailure>),
}

/// Time between readings — maestro's `ELEMENT_STABILITY_POLL_INTERVAL_MS`.
pub const POLL: Duration = Duration::from_millis(100);

/// How long a target may keep moving before the tap gives up — maestro's
/// `ELEMENT_STABILITY_TIMEOUT_MS`.
pub const LIMIT: Duration = Duration::from_millis(3000);

/// How a tap waits for its target to stop moving: for at most `limit`,
/// until `readings` readings in a row agree. The default is maestro's —
/// two readings, three seconds. One reading is no wait at all: the tap
/// uses the reading it found the target in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Settle {
    /// Longest the target may keep moving before the tap fails.
    pub limit: Duration,
    /// Readings in a row that must agree, counting the one the target
    /// was found in.
    pub readings: u32,
}

impl Settle {
    #[must_use]
    pub fn new(limit: Duration, readings: u32) -> Self {
        Self { limit, readings }
    }
}

impl Default for Settle {
    fn default() -> Self {
        Self::new(LIMIT, 2)
    }
}

/// The wait for a tap aimed at `first`, when the runner checks the frame it
/// is sent before touching: that check is the last of the readings that
/// must agree, so the host takes one fewer. Only for an aim at an element —
/// a bare point carries no frame for the runner to check.
#[must_use]
pub fn with_runner_check(settle: Settle, first: &Aim, runner_checks_frame: bool) -> Settle {
    if runner_checks_frame && first.2.is_some() {
        Settle::new(settle.limit, settle.readings.saturating_sub(1).max(1))
    } else {
        settle
    }
}

/// Do two readings of a frame put the element in the same place?
///
/// Every edge within one device-independent point. maestro compares for
/// exact equality; a point of slack costs nothing a tap can notice — a
/// touch target is at least 44 pt (Apple) or 48 dp (Material) across, so
/// a sub-point shift cannot move its centre off it — and it keeps a frame
/// reported in fractional points from reading as motion. Android reports
/// pixels, so the difference is divided by the device's pixels per point.
pub fn frames_agree(a: &Frame, b: &Frame, pixels_per_point: f64) -> bool {
    let within = |p: f64, q: f64| (p - q).abs() / pixels_per_point < 1.0;
    within(a.0, b.0) && within(a.1, b.1) && within(a.2, b.2) && within(a.3, b.3)
}

/// Two readings of an aim that agree: the same frame, or — for an aim with
/// no element to compare — the same point.
fn aims_agree(a: &Aim, b: &Aim, pixels_per_point: f64) -> bool {
    match (&a.2, &b.2) {
        (Some(x), Some(y)) => frames_agree(&x.frame, &y.frame, pixels_per_point),
        _ => a.0 == b.0 && a.1 == b.1,
    }
}

fn describe_target(aim: &Aim) -> String {
    aim.2.as_ref().map_or_else(
        || "the target".to_string(),
        |e| {
            if e.identifier.is_empty() {
                format!("the element labelled {:?}", e.label)
            } else {
                format!("id={}", e.identifier)
            }
        },
    )
}

fn describe(aim: &Aim) -> String {
    match &aim.2 {
        Some(e) => format!(
            "({:.0},{:.0} {:.0}×{:.0})",
            e.frame.0, e.frame.1, e.frame.2, e.frame.3
        ),
        None => format!("({:.3},{:.3})", aim.0, aim.1),
    }
}

/// Re-read the target until two consecutive readings agree, and return the
/// later one.
///
/// `first` is the reading the tap was about to use; it counts as the
/// first of the two, so a target already still costs one extra reading.
/// `reread` reads the tree once more: [`Reading::Gone`] is a reading in
/// which the target is absent (waited through, as maestro does), and an
/// error ends the wait with that error.
///
/// # Errors
///
/// At `limit`: the caller's not-found failure when the latest reading
/// found the target gone, saying where it was last seen; `TIMEOUT` when it
/// is present and still moving, naming two different readings. Whatever
/// `reread` returned, when it failed.
pub async fn until_aim_settles<F, Fut>(
    first: Aim,
    reread: F,
    pixels_per_point: f64,
    poll: Duration,
    limit: Duration,
) -> Result<Aim, ExpectationFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Reading, ExpectationFailure>>,
{
    until_settled(first, reread, pixels_per_point, poll, Settle::new(limit, 2)).await
}

/// [`until_aim_settles`] by a [`Settle`]: until `settle.readings` readings
/// in a row agree, for at most `settle.limit`.
///
/// # Errors
///
/// As [`until_aim_settles`]; a target that held still for fewer readings
/// than asked when the limit came is still moving.
pub async fn until_settled<F, Fut>(
    first: Aim,
    mut reread: F,
    pixels_per_point: f64,
    poll: Duration,
    settle: Settle,
) -> Result<Aim, ExpectationFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Reading, ExpectationFailure>>,
{
    until_settled_with(
        (first, ()),
        || {
            let reading = reread();
            async move {
                Ok(match reading.await? {
                    Reading::At(aim) => Ok((aim, ())),
                    Reading::Gone(failure) => Err(failure),
                })
            }
        },
        pixels_per_point,
        poll,
        settle,
    )
    .await
    .map(|(aim, ())| aim)
}

pub(crate) type ReadingWith<T> = Result<(Aim, T), Box<ExpectationFailure>>;

/// Return the data carried by the same read as the settled aim.
pub(crate) async fn until_settled_with<T, F, Fut>(
    first: (Aim, T),
    mut reread: F,
    pixels_per_point: f64,
    poll: Duration,
    settle: Settle,
) -> Result<(Aim, T), ExpectationFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<ReadingWith<T>, ExpectationFailure>>,
{
    if settle.readings <= 1 {
        return Ok(first);
    }
    let limit = settle.limit;
    let budget = crate::poll::Budget::new(limit);
    let mut last = first;
    let mut before = None;
    // readings in a row that agree with `last`, counting `last`
    let mut agreeing = 1;
    loop {
        tokio::time::sleep(poll).await;
        let look = budget.look();
        // The latest reading's failure, when it found the target gone.
        let gone = match reread().await? {
            Ok(now) => {
                if aims_agree(&last.0, &now.0, pixels_per_point) {
                    agreeing += 1;
                    if agreeing >= settle.readings {
                        return Ok(now);
                    }
                    last = now;
                } else {
                    agreeing = 1;
                    before = Some(std::mem::replace(&mut last, now).0);
                }
                None
            }
            Err(failure) => {
                agreeing = 1;
                Some(*failure)
            }
        };
        if !budget.spent_by(look) {
            continue;
        }
        let target = describe_target(&last.0);
        // Gone at the end: it left, it did not move. `before` is only ever
        // set by two present readings that differ, so without this a target
        // seen once and then gone for the rest of the wait was reported as
        // moving, with its one frame named as both "last two readings".
        if let Some(mut failure) = gone {
            failure.message = format!(
                "{target} was on screen and then gone: last seen at {}, absent from the \
                 latest reading after {} ms of waiting for it to hold still. {}",
                describe(&last.0),
                limit.as_millis(),
                failure.message
            );
            return Err(failure);
        }
        if agreeing > 1 {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::Timeout),
                message: format!(
                    "{target} had held still at {} for {agreeing} readings in a row when \
                     the {} ms ran out, and {} were asked for.",
                    describe(&last.0),
                    limit.as_millis(),
                    settle.readings
                ),
                hint: Some(
                    "ask for fewer readings or a longer limit (`--settle-frames`, \
                     `--settle-max-ms`), or wait for what moves it to finish first"
                        .into(),
                ),
                ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
            }));
        }
        let before = before.expect("the latest reading is present and differs from the one before");
        return Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::Timeout),
            message: format!(
                "{target} kept moving: its last two readings were {} then {}, and it did \
                 not hold still between two readings in {} ms. A touch aimed at where it \
                 was would land where it no longer is.",
                describe(&before),
                describe(&last.0),
                limit.as_millis()
            ),
            hint: Some(
                "wait for what moves it to finish (an entrance animation, a scroll's \
                 momentum, content still loading) — e.g. `waitForAnimationToEnd` before \
                 the tap"
                    .into(),
            ),
            ..FailureInit::caused_by(smix_error::Cause::App)
        }));
    }
}

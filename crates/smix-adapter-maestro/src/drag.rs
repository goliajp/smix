//! `drag:` — press, hold, move, rest, lift, as one touch.
//!
//! ```yaml
//! - drag:
//!     from: { id: weather_widget }   # an element, or a point "50%,80%"
//!     to: "50%,8%"                   # same forms
//!     hold: 500                      # ms still before moving
//!     duration: 800                  # ms moving
//!     release: 300                   # ms resting before the lift
//! ```

use std::sync::atomic::{AtomicBool, Ordering};

use serde_norway::{Mapping, Value};
use smix_driver::Places;
use smix_input::Drag;
use smix_selector::Selector;

use crate::parser::{millis, parse_point, selector_under};
use crate::runtime::AppLike;
use crate::{ParseError, Step};
use smix_sdk::{ExpectationFailure, FailureCode, FailureInit};

fn get<'a>(map: &'a Mapping, key: &str) -> Option<&'a Value> {
    map.get(Value::String(key.into()))
}

/// One end: a string is a point, a mapping is a selector (`point:` in it
/// included).
fn end(v: &Value, field: &str) -> Result<Selector, ParseError> {
    let point = |s: &str| {
        parse_point(s)
            .map(|(nx, ny)| Selector::Point { nx, ny })
            .map_err(|e| match e {
                ParseError::InvalidValue { reason, .. } => ParseError::InvalidValue {
                    field: field.into(),
                    reason,
                },
                other => other,
            })
    };
    match v {
        Value::String(s) => point(s),
        Value::Mapping(m) => match get(m, "point") {
            Some(Value::String(s)) if m.len() == 1 => point(s),
            Some(_) => Err(ParseError::InvalidValue {
                field: format!("{field}.point"),
                reason: "expected `point: \"X%,Y%\"` and nothing beside it".into(),
            }),
            None => selector_under(v, field),
        },
        other => Err(ParseError::InvalidValue {
            field: field.into(),
            reason: format!(
                "expected an element like `{{ id: … }}` or a point \"X%,Y%\", got {other:?}"
            ),
        }),
    }
}

fn ms(map: &Mapping, key: &str, default: u64) -> Result<u64, ParseError> {
    get(map, key).map_or(Ok(default), |v| millis(v, &format!("drag.{key}")))
}

pub(crate) fn parse(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "drag".into(),
        reason: "expected a mapping with `from:` and `to:`".into(),
    })?;
    let from = end(
        get(map, "from").ok_or_else(|| ParseError::MissingField("drag.from".into()))?,
        "drag.from",
    )?;
    let to = end(
        get(map, "to").ok_or_else(|| ParseError::MissingField("drag.to".into()))?,
        "drag.to",
    )?;
    let timing = Drag::new((0.5, 0.5), (0.5, 0.5))
        .with_hold_ms(ms(map, "hold", smix_input::DRAG_DEFAULT_HOLD_MS)?)
        .with_duration_ms(ms(map, "duration", smix_input::DRAG_DEFAULT_DURATION_MS)?)
        .with_release_ms(ms(map, "release", smix_input::DRAG_DEFAULT_RELEASE_MS)?);
    timing.check().map_err(|why| ParseError::InvalidValue {
        field: "drag".into(),
        reason: why,
    })?;
    Ok(Step::Drag(crate::DragArgs {
        from,
        to,
        hold_ms: timing.hold_ms,
        duration_ms: timing.duration_ms,
        release_ms: timing.release_ms,
    }))
}

/// A flow's app as what a place is read through.
pub(crate) struct Through<'a, A: AppLike + ?Sized>(pub(crate) &'a A);

#[async_trait::async_trait]
impl<A: AppLike + ?Sized> Places for Through<'_, A> {
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        self.0.place_tree().await
    }
    async fn text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure> {
        self.0.find_by_text_ocr(text, locales).await
    }
}

/// Where a flow drag's two ends are, looked for together.
///
/// For an end read from the tree itself, a tree without an app frame is
/// looked at again until the bound is spent and then said as that end not
/// found. An anchored end fails on such a tree at once with the read's own
/// failure, as `locate_all_for` does for every caller of a place.
pub(crate) async fn ends_at<A: AppLike + ?Sized>(
    app: &A,
    ends: &[Selector; 2],
) -> Result<[(f64, f64); 2], ExpectationFailure> {
    let framed = Framed {
        through: Through(app),
        unframed: AtomicBool::new(false),
    };
    let budget = smix_driver::poll::Budget::new(looked_for(ends));
    loop {
        let look = budget.look();
        let left = budget.limit().saturating_sub(budget.elapsed());
        match smix_driver::locate_all_for(&framed, [&ends[0], &ends[1]], left).await {
            Ok(at) => return Ok(at),
            Err(e) if framed.had_no_frame(&ends[e.which], &e.failure) => {
                if budget.spent_by(look) {
                    let end = if e.which == 0 { "from" } else { "to" };
                    return Err(not_found(&ends[e.which], end, "UnknownAppFrame"));
                }
                tokio::time::sleep(budget.pause()).await;
            }
            Err(e) => return Err(end_not_found(ends, e)),
        }
    }
}

/// A flow's app read for a drag, noting whether the latest tree it read
/// had no app frame.
struct Framed<'a, A: AppLike + ?Sized> {
    through: Through<'a, A>,
    unframed: AtomicBool,
}

impl<A: AppLike + ?Sized> Framed<'_, A> {
    /// Whether `failure`, for `end`, is the latest tree having no app frame,
    /// `end` being read from the tree itself: never for an anchored one.
    /// Such an end fails this way only on a tree read in the same pass; a
    /// read that failed and a chain (refused before any read) leave the
    /// note unset.
    fn had_no_frame(&self, end: &Selector, failure: &ExpectationFailure) -> bool {
        !matches!(end, Selector::AnchorRelative { .. })
            && matches!(
                smix_driver::TargetLook::of(end),
                Some(smix_driver::TargetLook::Tree)
            )
            && failure.code == FailureCode::DriverError
            && self.unframed.load(Ordering::Relaxed)
    }
}

#[async_trait::async_trait]
impl<A: AppLike + ?Sized> Places for Framed<'_, A> {
    async fn tree(&self) -> Result<smix_sdk::A11yNode, ExpectationFailure> {
        let read = self.through.tree().await;
        let unframed = read.as_ref().is_ok_and(|t| {
            matches!(
                smix_host_coord_resolver::norm_box(t.bounds, t.bounds),
                Err(smix_host_coord_resolver::HostResolveError::UnknownAppFrame)
            )
        });
        self.unframed.store(unframed, Ordering::Relaxed);
        read
    }
    async fn text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<smix_sdk::OcrFrame>, ExpectationFailure> {
        self.through.text_by_ocr(text, locales).await
    }
}

/// How long a flow's drag looks for its ends: the usual bound when either
/// end is looked for, an `ocrText:` one included; zero for two points.
fn looked_for(ends: &[Selector; 2]) -> std::time::Duration {
    if ends
        .iter()
        .all(|e| smix_driver::TargetLook::of(e).is_none())
    {
        std::time::Duration::ZERO
    } else {
        smix_driver::TargetLook::usual()
    }
}

/// A drag's end that was not there named as that end; any other failure
/// (a read that failed, an anchored point off the screen) as it is.
fn end_not_found(ends: &[Selector; 2], e: smix_driver::NotThere) -> ExpectationFailure {
    if e.failure.code != FailureCode::ElementNotFound {
        return e.failure;
    }
    let end = if e.which == 0 { "from" } else { "to" };
    not_found(&ends[e.which], end, &e.failure.message)
}

fn not_found(sel: &Selector, end: &str, why: &str) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("drag {end} {}: {why}", smix_sdk::describe_selector(sel)),
        selector: Some(sel.clone()),
        hint: Some(
            "each end of a drag is the centre of the named element, so it has to be on \
             screen; a place with nothing nameable takes a point, e.g. `to: \"50%,8%\"`"
                .into(),
        ),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(yaml: &str) -> Result<Step, ParseError> {
        parse(&serde_norway::from_str::<Value>(yaml).unwrap())
    }

    fn reason(e: ParseError) -> String {
        match e {
            ParseError::InvalidValue { field, reason } => format!("{field}: {reason}"),
            other => other.to_string(),
        }
    }

    #[test]
    fn an_element_to_a_point_with_the_default_timing() {
        let Step::Drag(crate::DragArgs {
            from,
            to,
            hold_ms,
            duration_ms,
            release_ms,
        }) = step("from: { id: widget }\nto: \"50%,8%\"").unwrap()
        else {
            panic!("not a drag")
        };
        assert!(matches!(from, Selector::Id { .. }), "{from:?}");
        assert_eq!(to, Selector::Point { nx: 0.5, ny: 0.08 });
        assert_eq!((hold_ms, duration_ms, release_ms), (500, 800, 300));
    }

    #[test]
    fn a_point_may_be_written_as_a_point_key_and_timings_are_read() {
        let Step::Drag(crate::DragArgs {
            from,
            hold_ms,
            duration_ms,
            release_ms,
            ..
        }) = step(
            "from: { point: \"20%,30%\" }\nto: \"80%,90%\"\nhold: 1500\nduration: 400\nrelease: 0",
        )
        .unwrap()
        else {
            panic!("not a drag")
        };
        assert_eq!(from, Selector::Point { nx: 0.2, ny: 0.3 });
        assert_eq!((hold_ms, duration_ms, release_ms), (1500, 400, 0));
    }

    #[test]
    fn both_ends_are_required() {
        assert!(
            step("from: \"50%,50%\"")
                .unwrap_err()
                .to_string()
                .contains("drag.to")
        );
        assert!(
            step("to: \"50%,50%\"")
                .unwrap_err()
                .to_string()
                .contains("drag.from")
        );
    }

    #[test]
    fn a_timing_the_runners_refuse_is_refused_here() {
        let e = reason(step("from: \"1%,1%\"\nto: \"2%,2%\"\nduration: 10").unwrap_err());
        assert!(e.starts_with("drag: duration 10 ms"), "{e}");
        let e = reason(step("from: \"1%,1%\"\nto: \"2%,2%\"\nhold: 20000").unwrap_err());
        assert!(e.starts_with("drag: hold"), "{e}");
    }

    #[test]
    fn a_point_off_the_screen_names_its_end() {
        let e = reason(step("from: \"150%,50%\"\nto: \"2%,2%\"").unwrap_err());
        assert!(e.starts_with("drag.from"), "{e}");
    }
}

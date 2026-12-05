//! `extendedWaitUntil` and `stays`: a condition on one element, waited
//! for or held to.
//!
//! - `extendedWaitUntil: { visible | notVisible: <selector>, timeout }`
//! - `extendedWaitUntil: { shown: { <selector>, atLeast | below }, timeout }`
//! - `stays: { visible | notVisible | shown: …, for: <duration> | during: [<steps>] }`

use serde_norway::Value;

use super::{
    get_spelled, parse_block_options, parse_step_sequence, reject_unknown_keys,
    split_bounds_mapping, video::millis, visible_to_selector,
};
use crate::{Condition, ParseError, Shown, ShownBound, Span, Step};

pub(super) fn parse_extended_wait_until(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "extendedWaitUntil".into(),
        reason: "expected a mapping".into(),
    })?;
    let timeout_ms = map
        .get(Value::String("timeout".into()))
        .and_then(Value::as_u64)
        .ok_or_else(|| ParseError::MissingField("extendedWaitUntil.timeout".into()))?;
    // visible XOR notVisible XOR shown, resolved at parse time
    if let Some(visible) = map.get(Value::String("visible".into())) {
        Ok(Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
            selector: visible_to_selector(visible)?,
            timeout_ms,
            expect_visible: true,
        }))
    } else if let Some(not_visible) = map.get(Value::String("notVisible".into())) {
        Ok(Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
            selector: visible_to_selector(not_visible)?,
            timeout_ms,
            expect_visible: false,
        }))
    } else if let Some(shown) = map.get(Value::String("shown".into())) {
        Ok(Step::ExtendedWaitUntilShown(
            crate::ExtendedWaitUntilShownArgs {
                shown: parse_shown(shown, "extendedWaitUntil.shown")?,
                timeout_ms,
            },
        ))
    } else {
        Err(ParseError::MissingField(
            "extendedWaitUntil.visible, extendedWaitUntil.notVisible or extendedWaitUntil.shown"
                .into(),
        ))
    }
}

/// `{ <selector>, atLeast: 0.9 }` or `{ <selector>, below: 0.7 }`: one of
/// the two, a fraction of the element's frame from 0 to 1.
fn parse_shown(v: &Value, field: &str) -> Result<Shown, ParseError> {
    let (selector, map) = split_bounds_mapping(v, field, &["atLeast", "below"])?;
    let fraction = |key: &str| -> Result<Option<f64>, ParseError> {
        let Some(n) = get_spelled(map, key) else {
            return Ok(None);
        };
        match n.as_f64() {
            Some(f) if (0.0..=1.0).contains(&f) => Ok(Some(f)),
            _ => Err(ParseError::InvalidValue {
                field: format!("{field}.{key}"),
                reason: format!(
                    "expected a fraction of the element's frame from 0 to 1 (0.7 for 70%), got {n:?}"
                ),
            }),
        }
    };
    let bound = match (fraction("atLeast")?, fraction("below")?) {
        (Some(f), None) => ShownBound::AtLeast(f),
        (None, Some(f)) => ShownBound::Below(f),
        (Some(_), Some(_)) => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: "give one of `atLeast` and `below`, not both".into(),
            });
        }
        (None, None) => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: "give how much of it must show: `atLeast: 0.9` or `below: 0.7`".into(),
            });
        }
    };
    Ok(Shown { selector, bound })
}

/// `stays: { <condition>, for | during, optional? }`.
pub(super) fn parse_stays(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "stays".into(),
        reason: format!(
            "expected a mapping of one condition (visible / notVisible / shown) and for or \
             during, got {v:?}"
        ),
    })?;
    reject_unknown_keys(
        map,
        "stays",
        "stays",
        &[
            "visible",
            "notVisible",
            "shown",
            "for",
            "during",
            "optional",
            "label",
        ],
        &[],
    )?;
    let given: Vec<&str> = ["visible", "notVisible", "shown"]
        .into_iter()
        .filter(|k| get_spelled(map, k).is_some())
        .collect();
    let [key] = given[..] else {
        return Err(ParseError::InvalidValue {
            field: "stays".into(),
            reason: format!(
                "give exactly one condition, `visible`, `notVisible` or `shown`; got {}",
                if given.is_empty() {
                    "none".to_string()
                } else {
                    given.join(" and ")
                }
            ),
        });
    };
    let value = get_spelled(map, key).expect("filtered on it");
    let condition = match key {
        "visible" => Condition::Visible(visible_to_selector(value)?),
        "notVisible" => Condition::NotVisible(visible_to_selector(value)?),
        _ => Condition::Shown(parse_shown(value, "stays.shown")?),
    };
    let span = match (get_spelled(map, "for"), get_spelled(map, "during")) {
        (Some(f), None) => Span::For(millis(f).ok_or_else(|| ParseError::InvalidValue {
            field: "stays.for".into(),
            reason: format!("expected milliseconds, or a number with ms or s (`3s`), got {f:?}"),
        })?),
        (None, Some(d)) => {
            let steps = parse_step_sequence(d, "stays.during")?;
            if steps.is_empty() {
                // a span of no steps is a watch over no time: it would pass
                // having looked at nothing
                return Err(ParseError::InvalidValue {
                    field: "stays.during".into(),
                    reason: "`during` is empty: a watch needs at least one step to span".into(),
                });
            }
            Span::During(steps)
        }
        (Some(_), Some(_)) => {
            return Err(ParseError::InvalidValue {
                field: "stays".into(),
                reason: "give one of `for` and `during`, not both".into(),
            });
        }
        (None, None) => {
            return Err(ParseError::InvalidValue {
                field: "stays".into(),
                reason: "give how long it must hold: `for: 3s`, or `during: [<steps>]`".into(),
            });
        }
    };
    let mut own = serde_norway::Mapping::new();
    for k in ["optional", "label"] {
        if let Some(o) = get_spelled(map, k) {
            own.insert(Value::String(k.into()), o.clone());
        }
    }
    let opts = parse_block_options(&own, "stays")?;
    Ok(Step::Stays(crate::StaysArgs {
        condition,
        span,
        opts,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> Result<Step, ParseError> {
        parse_stays(&serde_norway::from_str(yaml).expect("yaml"))
    }

    fn wait(yaml: &str) -> Result<Step, ParseError> {
        parse_extended_wait_until(&serde_norway::from_str(yaml).expect("yaml"))
    }

    #[test]
    fn stays_takes_a_shown_bound_for_a_length_of_time() {
        let Step::Stays(crate::StaysArgs {
            condition: Condition::Shown(s),
            span: Span::For(ms),
            ..
        }) = parse("{ shown: { id: fab, atLeast: 0.9 }, for: 3.5s }").expect("ok")
        else {
            panic!("not a stays over shown");
        };
        assert_eq!(s.bound, ShownBound::AtLeast(0.9));
        assert_eq!(ms, 3500);
    }

    #[test]
    fn stays_takes_visible_while_steps_run() {
        let Step::Stays(crate::StaysArgs {
            condition: Condition::Visible(_),
            span: Span::During(steps),
            ..
        }) = parse("{ visible: { id: fab }, during: [ { tapOn: { id: row } } ] }").expect("ok")
        else {
            panic!("not a stays over visible");
        };
        assert_eq!(steps.len(), 1);
    }

    #[test]
    fn stays_refuses_what_it_cannot_judge() {
        for bad in [
            "{ shown: { id: fab, atLeast: 0.9 } }",
            "{ shown: { id: fab, atLeast: 0.9 }, for: 1s, during: [ back ] }",
            "{ visible: { id: a }, notVisible: { id: b }, for: 1s }",
            "{ for: 1s }",
            "{ shown: { id: fab }, for: 1s }",
            "{ shown: { id: fab, atLeast: 0.9, below: 0.5 }, for: 1s }",
            "{ shown: { id: fab, atLeast: 90 }, for: 1s }",
            "{ visible: { id: fab }, during: [] }",
            "{ visible: { id: fab }, for: soon }",
            "{ visible: { id: fab }, for: 1s, within: 2s }",
        ] {
            assert!(parse(bad).is_err(), "took {bad}");
        }
    }

    #[test]
    fn extended_wait_until_takes_shown_and_keeps_its_two_old_arms() {
        let Step::ExtendedWaitUntilShown(crate::ExtendedWaitUntilShownArgs { shown, timeout_ms }) =
            wait("{ shown: { id: fab, below: 0.7 }, timeout: 6000 }").expect("ok")
        else {
            panic!("not a shown wait");
        };
        assert_eq!((shown.bound, timeout_ms), (ShownBound::Below(0.7), 6000));
        assert!(matches!(
            wait("{ visible: { id: fab }, timeout: 10 }"),
            Ok(Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
                expect_visible: true,
                ..
            }))
        ));
        assert!(matches!(
            wait("{ notVisible: { id: fab }, timeout: 10 }"),
            Ok(Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
                expect_visible: false,
                ..
            }))
        ));
        assert!(wait("{ timeout: 10 }").is_err());
    }
}

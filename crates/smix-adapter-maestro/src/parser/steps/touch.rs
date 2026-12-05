//! Gestures other than a plain tap: scrolling, swiping, double, repeated and long presses.

use crate::parser::*;

pub(crate) const SCROLL_UNTIL_VISIBLE_REFUSED: &[(&str, &str)] = &[
    (
        "speed",
        "maestro's swipe duration; smix's single swipe is a fixed gesture on both \
         runners and has no duration to set. Drop the key",
    ),
    (
        "waitToSettleTimeoutMs",
        "maestro's wait for the screen to settle after each swipe; smix looks \
         again after every swipe and has no settle wait to tune. Drop the key",
    ),
];

pub(crate) fn parse_scroll_until_visible(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "scrollUntilVisible".into(),
        reason: "expected a mapping".into(),
    })?;
    reject_unknown_keys(
        map,
        "scrollUntilVisible",
        "scrollUntilVisible",
        crate::SCROLL_UNTIL_VISIBLE_KEYS,
        SCROLL_UNTIL_VISIBLE_REFUSED,
    )?;
    let element = map
        .get(Value::String("element".into()))
        .ok_or_else(|| ParseError::MissingField("scrollUntilVisible.element".into()))?;
    let selector = visible_to_selector(element)?;
    let direction = match map.get(Value::String("direction".into())) {
        Some(d) => string_value(d, "scrollUntilVisible.direction")?,
        None => "down".to_string(),
    };
    let defaults = smix_driver::ScrollUntil::default();
    let visibility = match map.get(Value::String("visibilityPercentage".into())) {
        Some(p) => visibility_share(p)?,
        None => defaults.reach.visibility,
    };
    let center_element = match map.get(Value::String("centerElement".into())) {
        Some(c) => c.as_bool().ok_or_else(|| ParseError::InvalidValue {
            field: "scrollUntilVisible.centerElement".into(),
            reason: format!("expected true or false, got {c:?}"),
        })?,
        None => defaults.reach.center_element,
    };
    let timeout = match map.get(Value::String("timeout".into())) {
        Some(t) => std::time::Duration::from_millis(millis(t, "scrollUntilVisible.timeout")?),
        None => defaults.timeout,
    };
    Ok(Step::ScrollUntilVisible(crate::ScrollUntilVisibleArgs {
        selector,
        direction,
        until: smix_driver::ScrollUntil {
            reach: smix_driver::Reach {
                visibility,
                center_element,
            },
            timeout,
        },
        opts: parse_block_options(map, "scrollUntilVisible")?,
    }))
}

pub(crate) fn parse_swipe(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "swipe".into(),
        reason: "expected a mapping".into(),
    })?;
    // maestro's directional form: `swipe: { direction: UP }` is a
    // finger swipe across the middle 40% of the screen. Desugared to
    // the same from/to coordinates maestro uses, so both forms ride
    // one Step. This form used to be rejected with MissingField
    // ("swipe.from") — a maestro-parity gap.
    if let Some(dir) = map
        .get(Value::String("direction".into()))
        .and_then(Value::as_str)
    {
        let (from, to) = match dir.to_ascii_lowercase().as_str() {
            "up" => ((0.5, 0.7), (0.5, 0.3)),
            "down" => ((0.5, 0.3), (0.5, 0.7)),
            "left" => ((0.7, 0.5), (0.3, 0.5)),
            "right" => ((0.3, 0.5), (0.7, 0.5)),
            other => {
                return Err(ParseError::InvalidValue {
                    field: "swipe.direction".into(),
                    reason: format!("unknown direction {other:?} — UP/DOWN/LEFT/RIGHT"),
                });
            }
        };
        return Ok(Step::Swipe(crate::SwipeArgs { from, to }));
    }
    // `over:` — the swipe happens inside one element's box, and the
    // numbers are shares of THAT box rather than of the screen. Checked
    // before from/to because its from/to mean something different: 0.3
    // is three tenths of the element, not of the display.
    //
    // The selector comes from `visible_to_selector`, the one function
    // every selector position calls, so a two-key map cannot mean one
    // thing here and another in `tapOn`.
    if let Some(over) = map.get(Value::String("over".into())) {
        let selector = visible_to_selector(over)?;
        let from = parse_share(
            map.get(Value::String("from".into()))
                .or_else(|| map.get(Value::String("start".into())))
                .ok_or_else(|| ParseError::MissingField("swipe.from".into()))?,
            "swipe.from",
        )?;
        let to = parse_share(
            map.get(Value::String("to".into()))
                .or_else(|| map.get(Value::String("end".into())))
                .ok_or_else(|| ParseError::MissingField("swipe.to".into()))?,
            "swipe.to",
        )?;
        return Ok(Step::SwipeOver(crate::SwipeOverArgs { selector, from, to }));
    }
    // `start`/`end` are the spelling the yaml reference documents;
    // `from`/`to` is what the parser has always accepted. Both work —
    // the doc and the code disagreed, and the doc's form was the one
    // that failed.
    let from = parse_xy(
        map.get(Value::String("from".into()))
            .or_else(|| map.get(Value::String("start".into())))
            .ok_or_else(|| ParseError::MissingField("swipe.from".into()))?,
        "swipe.from",
    )?;
    let to = parse_xy(
        map.get(Value::String("to".into()))
            .or_else(|| map.get(Value::String("end".into())))
            .ok_or_else(|| ParseError::MissingField("swipe.to".into()))?,
        "swipe.to",
    )?;
    Ok(Step::Swipe(crate::SwipeArgs { from, to }))
}

// Default duration (ms) for maestro `longPressOn`. The maestro CLI
// docs specify 0.5s, which also matches the XCUIElement
// press(forDuration:) convention.
pub(crate) const LONG_PRESS_DEFAULT_MS: u64 = 500;

// DoubleTapOn has a single arm: a scalar string becomes a text
// selector; a mapping accepts the full selector set
// (id/text/label/...). Sub-parameters maestro has not documented are
// not accepted.
pub(crate) fn parse_double_tap_on(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => visible_to_selector(v)?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "doubleTapOn".into(),
                reason: format!("expected string or map, got {other:?}"),
            });
        }
    };
    Ok(Step::DoubleTapOn(crate::DoubleTapOnArgs { selector }))
}

/// `repeatTap: { <selector>, times, intervalMs?, holdMs? }`.
///
/// A mapping only: a bare selector would be a tap, and `times` is the
/// whole point. Selector keys are read by the same
/// [`visible_to_selector`] every other verb uses, so `id` / `text` /
/// `label` / `fallback` all work here without a second vocabulary.
pub(crate) fn parse_repeat_tap(v: &Value) -> Result<Step, ParseError> {
    let Value::Mapping(map) = v else {
        return Err(ParseError::InvalidValue {
            field: "repeatTap".into(),
            reason: format!("expected a map with a selector and `times`, got {v:?}"),
        });
    };
    let selector = visible_to_selector(v)?;
    let times =
        whole_count(map, "repeatTap", "times", 1)?.ok_or_else(|| ParseError::InvalidValue {
            field: "repeatTap.times".into(),
            reason: "required: how many touches to send".into(),
        })?;
    Ok(Step::RepeatTap(crate::RepeatTapArgs {
        selector,
        times,
        interval_ms: whole_count(map, "repeatTap", "intervalMs", 0)?,
        hold_ms: whole_count(map, "repeatTap", "holdMs", 0)?,
    }))
}

// LongPressOn has two forms: scalar (default duration) or mapping
// (selector fields + optional `duration: <ms>`). maestro documents
// the field name as `duration`, in milliseconds.
/// Shortest hold that can contain a capture whole.
///
/// Measured on iPhone 17 Pro / iOS 26.5: the gesture call carries
/// 290-342ms of overhead independent of the hold, and a `simctl`
/// screenshot takes 190-290ms alone and up to ~350ms while the runner
/// is working. A hold of 800ms leaves ~470ms certainly held, which
/// admits exactly one capture — and a flow written at 800ms produced
/// exactly one placed frame, so this is the boundary rather than a
/// margin around it.
pub(crate) const CAPTURE_DURING_MIN_MS: u64 = 800;

pub(crate) fn parse_long_press_on(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::LongPressOn(crate::LongPressOnArgs {
            selector: Selector::Text {
                text: text_to_pattern(s),
                modifiers: Modifiers::default(),
            },
            duration_ms: LONG_PRESS_DEFAULT_MS,
            capture_during: false,
        })),
        Value::Mapping(m) => {
            // A place with nothing nameable — an empty spot on a home
            // screen — is pressed by point.
            let selector = match m.get(Value::String("point".into())) {
                Some(Value::String(p)) => {
                    let (nx, ny) = parse_point(p)?;
                    Selector::Point { nx, ny }
                }
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "longPressOn.point".into(),
                        reason: format!("expected \"X%,Y%\", got {other:?}"),
                    });
                }
                None => visible_to_selector(v)?,
            };
            let duration_ms = m
                .get(Value::String("duration".into()))
                .and_then(Value::as_u64)
                .unwrap_or(LONG_PRESS_DEFAULT_MS);
            let capture_during = m
                .get(Value::String("captureDuring".into()))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            // Refuse a window nothing can be captured inside rather
            // than run and hand back frames that are all "could not be
            // placed". Resolving the element runs before the touch goes
            // down, and a capture is not instantaneous; both come out
            // of the hold.
            if capture_during && matches!(selector, Selector::Point { .. }) {
                return Err(ParseError::InvalidValue {
                    field: "longPressOn.captureDuring".into(),
                    reason: "captureDuring places frames against the pressed element's \
                             touch, and a point has no element; name the element"
                        .into(),
                });
            }
            if capture_during && duration_ms < CAPTURE_DURING_MIN_MS {
                return Err(ParseError::InvalidValue {
                    field: "longPressOn.duration".into(),
                    reason: format!(
                        "captureDuring needs a hold of at least {CAPTURE_DURING_MIN_MS}ms \
                         and this one is {duration_ms}ms. A capture takes around 230ms \
                         and the element is resolved before the touch goes down, so a \
                         shorter hold leaves no stretch that a frame provably sits \
                         inside — every frame would come back unplaceable"
                    ),
                });
            }
            Ok(Step::LongPressOn(crate::LongPressOnArgs {
                selector,
                duration_ms,
                capture_during,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "longPressOn".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

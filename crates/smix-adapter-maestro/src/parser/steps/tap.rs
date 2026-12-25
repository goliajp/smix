//! `tapOn`, in all its forms.

use crate::parser::*;

/// maestro's default gap between repeated taps, in milliseconds.
pub(crate) const TAP_ON_REPEAT_DELAY_MS: u32 = 100;

/// `tapOn: { <selector>, repeat: N, delay: ms }` — maestro's repeated tap:
/// the target found once and tapped `repeat` times, `delay` ms apart. It is
/// the same act as `repeatTap`, so it becomes one.
///
/// What a repeated tap cannot carry is refused by name rather than dropped:
/// `optional` and `dispatch` are single-tap options here, and a `point`
/// has nothing to find once.
pub(crate) fn parse_tap_on_repeated(map: &serde_norway::Mapping) -> Result<Step, ParseError> {
    let repeat = whole_count(map, "tapOn", "repeat", 1)?;
    let delay = whole_count(map, "tapOn", "delay", 0)?;
    let Some(times) = repeat else {
        return Err(ParseError::InvalidValue {
            field: "tapOn.delay".into(),
            reason: "`delay` is the gap between repeated taps; give `repeat` too".into(),
        });
    };
    for key in ["point", "optional", "dispatch"] {
        if map.contains_key(Value::String(key.into())) {
            return Err(ParseError::InvalidValue {
                field: format!("tapOn.{key}"),
                reason: format!(
                    "`{key}` does not go with `repeat` — a repeated tap finds its target once and taps it; drop one of them"
                ),
            });
        }
    }
    let mut single = map.clone();
    single.remove(Value::String("repeat".into()));
    single.remove(Value::String("delay".into()));
    let tap = parse_tap_on(&Value::Mapping(single))?;
    if times == 1 {
        return Ok(tap);
    }
    let Step::TapOn(crate::TapOnArgs {
        selector,
        timeout_ms,
        ..
    }) = tap
    else {
        unreachable!("a tapOn map without `point` is a selector tap");
    };
    Ok(Step::RepeatTap(crate::RepeatTapArgs {
        selector,
        times,
        interval_ms: Some(delay.unwrap_or(TAP_ON_REPEAT_DELAY_MS)),
        hold_ms: None,
        timeout_ms,
    }))
}

pub(crate) fn parse_tap_on(v: &Value) -> Result<Step, ParseError> {
    match v {
        // short form: `tapOn: "Counting"`
        Value::String(s) => Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Text {
                text: text_to_pattern(s),
                modifiers: Modifiers::default(),
            },
            optional: false,
            dispatch: None,
            timeout_ms: None,
        })),
        // full form: `tapOn: { id|text|point, index?, optional?, dispatch?, timeout? }`
        Value::Mapping(map) if crate::until_effect::asks_for_effect(map) => {
            let action = parse_tap_on(&Value::Mapping(crate::until_effect::action_part(map)))?;
            if !matches!(action, Step::TapOn(..)) {
                return Err(ParseError::InvalidValue {
                    field: "tapOn.until".into(),
                    reason: "an effect is waited for after a tap on an element; a point or a \
                             repeated tap does not take one"
                        .into(),
                });
            }
            crate::until_effect::wrap("tapOn", action, map)
        }
        Value::Mapping(map)
            if map.contains_key(Value::String("repeat".into()))
                || map.contains_key(Value::String("delay".into())) =>
        {
            parse_tap_on_repeated(map)
        }
        Value::Mapping(map) => parse_tap_on_map(map),
        other => Err(ParseError::InvalidValue {
            field: "tapOn".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

pub(crate) fn parse_tap_on_map(map: &serde_norway::Mapping) -> Result<Step, ParseError> {
    let optional = opt_bool(map, "tapOn", "optional")?.unwrap_or(false);
    // `xcui` is the element-anchored tap SwiftUI modal dismiss bindings
    // need (it requires `id:`); `daemonProxy` synthesizes through the
    // runner daemon for stubborn RN pressables. Absent is default routing.
    let dispatch = match opt_str(map, "tapOn", "dispatch")? {
        None => None,
        Some("xcui") => Some(crate::TapDispatch::Xcui),
        Some("daemonProxy" | "daemonproxy") => Some(crate::TapDispatch::DaemonProxy),
        Some(other) => {
            return Err(ParseError::InvalidValue {
                field: "tapOn.dispatch".into(),
                reason: format!("unknown dispatch `{other}`; accepted: xcui, daemonProxy"),
            });
        }
    };
    // a place with nothing nameable: read alone, by its own step
    if get_spelled(map, "point").is_some() {
        with_lead(map, "tapOn", "point", &[])?;
        let point = opt_str(map, "tapOn", "point")?.expect("just seen");
        let (nx, ny) = parse_point(point)?;
        return Ok(Step::TapAtPoint(crate::TapAtPointArgs { nx, ny }));
    }
    let own = smix_verbs::verb_keys("tapOn")
        .expect("tapOn has a row")
        .own();
    let mut selector_part = map.clone();
    for key in own {
        selector_part.remove(Value::String((*key).into()));
    }
    Ok(Step::TapOn(crate::TapOnArgs {
        selector: selector_from_map(&selector_part, "tapOn")?,
        optional,
        dispatch,
        timeout_ms: look_timeout(map, "tapOn")?,
    }))
}

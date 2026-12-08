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
    let Step::TapOn(crate::TapOnArgs { selector, .. }) = tap else {
        unreachable!("a tapOn map without `point` is a selector tap");
    };
    Ok(Step::RepeatTap(crate::RepeatTapArgs {
        selector,
        times,
        interval_ms: Some(delay.unwrap_or(TAP_ON_REPEAT_DELAY_MS)),
        hold_ms: None,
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
        })),
        // full form: `tapOn: { id|text|point, index?, optional?, dispatch? }`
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
    let optional = map
        .get(Value::String("optional".into()))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // Explicit dispatch-mechanism override. `xcui`
    // (XCUIElement-anchored tap, needed for SwiftUI modal
    // dismiss bindings; requires `id:`) or `daemonProxy`
    // (XCTRunnerDaemonSession synthesize for stubborn RN
    // Pressables). Absent = default routing.
    let dispatch: Option<crate::TapDispatch> = match map.get(Value::String("dispatch".into())) {
        None => None,
        Some(raw) => {
            let s = raw.as_str().ok_or_else(|| ParseError::InvalidValue {
                field: "tapOn.dispatch".into(),
                reason: format!("expected string, got {raw:?}"),
            })?;
            match s {
                "xcui" => Some(crate::TapDispatch::Xcui),
                "daemonProxy" | "daemonproxy" => Some(crate::TapDispatch::DaemonProxy),
                other => {
                    return Err(ParseError::InvalidValue {
                        field: "tapOn.dispatch".into(),
                        reason: format!("unknown dispatch `{other}`; accepted: xcui, daemonProxy"),
                    });
                }
            }
        }
    };

    locales_go_with_ocr(map, "tapOn")?;

    // point form is escape hatch — independent variant
    if let Some(point) = map
        .get(Value::String("point".into()))
        .and_then(Value::as_str)
    {
        with_lead(map, "tapOn", "point", &[])?;
        let (nx, ny) = parse_point(point)?;
        return Ok(Step::TapAtPoint(crate::TapAtPointArgs { nx, ny }));
    }

    let mut modifiers = modifiers_from(map, "tapOn")?;
    // Same rule as `visible_to_selector`: the most specific
    // base key wins and the others become constraints on the
    // same node. Both sites call the one function, so the
    // meaning of a two-key map cannot drift between verbs.
    if let Some(base) = chosen_base(map) {
        fold_secondary_bases(map, base, "tapOn", &mut modifiers)?;
        if base == "id"
            && let Some(id) = map.get(Value::String("id".into())).and_then(Value::as_str)
        {
            return Ok(Step::TapOn(crate::TapOnArgs {
                selector: Selector::Id {
                    id: id.to_string(),
                    modifiers,
                },
                optional,
                dispatch,
            }));
        }
    }
    let modifiers = modifiers;

    if let Some(raw) = map.get(Value::String("text".into()))
        && let Some(pattern) = text_pattern_from(raw, "tapOn.text")
    {
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Text {
                text: pattern?,
                modifiers,
            },
            optional,
            dispatch,
        }));
    }
    if let Some(id) = map.get(Value::String("id".into())).and_then(Value::as_str) {
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Id {
                id: id.to_string(),
                modifiers,
            },
            optional,
            dispatch,
        }));
    }
    // `localized_text: { en: "...", ja: "...", es: "..." }`
    // per-locale text table. Adapter desugars to Selector::Text
    // before dispatch based on last_locale state.
    if let Some(loc_map) = map
        .get(Value::String("localizedText".into()))
        .or_else(|| map.get(Value::String("localized_text".into())))
        .and_then(Value::as_mapping)
    {
        let table = parse_localized_table(loc_map, "tapOn.localized_text")?;
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::LocalizedText {
                localized_text: table,
                modifiers,
            },
            optional,
            dispatch,
        }));
    }
    // `ocrText: "Submit"` (short) or
    // `ocrText: { text: "送信", locales: ["ja"] }` (full). Apple Vision
    // OCR sense layer. Adapter dispatches directly via
    // App::find_by_text_ocr + tap_at_norm_coord, bypassing resolver.
    if let Some(raw) = map.get(Value::String("ocrText".into())) {
        let (text, locales) = parse_ocr_text(raw, map, "tapOn.ocrText")?;
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::OcrText {
                ocr_text: text,
                locales,
                modifiers,
            },
            optional,
            dispatch,
        }));
    }
    // `anchored: { anchor: {<selector>}, dx: <f>, dy: <f> }`
    // (escape hatch). Resolve anchor centroid + (dx, dy)
    // normalized shift → tap_at_norm_coord. Adapter dispatches
    // directly; resolver never sees AnchorRelative.
    // `anchorRelative` alias accepted (docs promised it).
    if let Some(raw) = map
        .get(Value::String("anchored".into()))
        .or_else(|| map.get(Value::String("anchorRelative".into())))
    {
        let (anchor, dx, dy) = parse_anchored(raw, "tapOn.anchored")?;
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::AnchorRelative {
                anchor: Box::new(anchor),
                dx,
                dy,
            },
            optional,
            dispatch,
        }));
    }
    // `fallback: [<selector1>, <selector2>, ...]` (sequential
    // chain). Adapter iterates the chain, first hit wins.
    if let Some(raw) = map.get(Value::String("fallback".into())) {
        let chain = parse_fallback_chain(raw, "tapOn.fallback")?;
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Fallback { fallback: chain },
            optional,
            dispatch,
        }));
    }
    // `role: <role>` (+ optional `name:` pattern).
    // Wire type `Selector::Role` has existed since v5.x for the
    // resolver path; docs promised the yaml shape but the
    // parser did not accept it. Now it does.
    if let Some(role_raw) = map.get(Value::String("role".into())) {
        let role = parse_role_yaml(role_raw, "tapOn")?;
        let name = parse_role_name_yaml(map, "tapOn")?;
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Role {
                role,
                name,
                modifiers,
            },
            optional,
            dispatch,
        }));
    }
    // `label: <string>` for accessibilityLabel (iOS)
    // / contentDescription (Android) strict equal. Same
    // documented-but-unimplemented gap as `role:`.
    if let Some(label) = map
        .get(Value::String("label".into()))
        .and_then(Value::as_str)
    {
        return Ok(Step::TapOn(crate::TapOnArgs {
            selector: Selector::Label {
                label: label.to_string(),
                modifiers,
            },
            optional,
            dispatch,
        }));
    }

    Err(ParseError::InvalidValue {
        field: "tapOn".into(),
        reason: "expected `text`, `id`, `label`, `role`, `point`, `localized_text`, `ocrText`, `anchored`, or `fallback` key".into(),
    })
}

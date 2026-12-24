//! Values shared by several verbs: points, counts, scalars, durations, shares, bounds.

use super::*;

/// A count under `key`: absent is `None`; anything but a whole number
/// from `least` up to `u32::MAX` is refused, naming `verb.key`. Checked
/// rather than cast, so a count too big for the wire is not quietly
/// wrapped to a small one.
pub(crate) fn whole_count(
    map: &serde_norway::Mapping,
    verb: &str,
    key: &str,
    least: u64,
) -> Result<Option<u32>, ParseError> {
    let Some(raw) = map.get(Value::String(key.into())) else {
        return Ok(None);
    };
    raw.as_u64()
        .filter(|n| *n >= least)
        .and_then(|n| u32::try_from(n).ok())
        .map(Some)
        .ok_or_else(|| ParseError::InvalidValue {
            field: format!("{verb}.{key}"),
            reason: format!(
                "expected a whole number from {least} to {}, got {raw:?}",
                u32::MAX
            ),
        })
}

pub(crate) fn parse_point(s: &str) -> Result<(f64, f64), ParseError> {
    // The reading of `%` and the refusal of pixels both live in
    // `smix_selector::point_from_str` — three surfaces type a point now,
    // and the last time two of them owned a copy of a vocabulary the
    // copies disagreed. What stays here is the field name, which is the
    // only part that is yaml's.
    smix_selector::point_from_str(s).map_err(|reason| ParseError::InvalidValue {
        field: "tapOn.point".into(),
        reason,
    })
}

pub(crate) fn string_value(v: &Value, field: &str) -> Result<String, ParseError> {
    v.as_str()
        .map(str::to_string)
        .ok_or_else(|| ParseError::InvalidValue {
            field: field.into(),
            reason: format!("expected a string, got {v:?}"),
        })
}

/// A scalar as text: strings verbatim, booleans and numbers as yaml
/// prints them. `env: { N: 3 }` is `"3"` to the flow that reads it.
pub(crate) fn scalar_text(v: &Value, field: &str) -> Result<String, ParseError> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Number(n) => Ok(n.to_string()),
        other => Err(ParseError::InvalidValue {
            field: field.into(),
            reason: format!("expected a string, number or boolean, got {other:?}"),
        }),
    }
}

pub(crate) fn parse_block_options(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<BlockOptions, ParseError> {
    let label = match map.get(Value::String("label".into())) {
        Some(v) => Some(string_value(v, &format!("{field}.label"))?),
        None => None,
    };
    let optional = match map.get(Value::String("optional".into())) {
        Some(v) => v.as_bool().ok_or_else(|| ParseError::InvalidValue {
            field: format!("{field}.optional"),
            reason: format!("expected true or false, got {v:?}"),
        })?,
        None => false,
    };
    Ok(BlockOptions { label, optional })
}

/// `visibilityPercentage` as a share. Taken at its word: maestro divides
/// with integers (`visibilityPercentage / 100`), so every value below 100
/// becomes 0 there and means "any match"; 50 here means half.
pub(crate) fn visibility_share(v: &Value) -> Result<f64, ParseError> {
    match v.as_u64() {
        Some(p @ 1..=100) => Ok(p as f64 / 100.0),
        _ => Err(ParseError::InvalidValue {
            field: "scrollUntilVisible.visibilityPercentage".into(),
            reason: format!("expected a whole number from 1 to 100, got {v:?}"),
        }),
    }
}

/// Milliseconds, written as a number or — maestro's schema types these
/// as strings — a string of digits.
/// `timeout:` of a gesture on an element: how long it is looked for.
pub(crate) fn look_timeout(
    map: &serde_norway::Mapping,
    verb: &str,
) -> Result<Option<u64>, ParseError> {
    map.get(Value::String("timeout".into()))
        .map(|v| millis(v, &format!("{verb}.timeout")))
        .transpose()
}

pub(crate) fn millis(v: &Value, field: &str) -> Result<u64, ParseError> {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .ok_or_else(|| ParseError::InvalidValue {
            field: field.into(),
            reason: format!("expected milliseconds as a whole number, got {v:?}"),
        })
}

/// A share of an element's box: a bare number is the along-axis share
/// with the cross axis centred, and `{x, y}` gives both.
///
/// `from: 0.3` is what a caller writes when dragging a timeline, and it
/// means "three tenths along, halfway across" — the cross axis defaulting
/// to the middle because a drag along a strip has one interesting axis
/// and guessing the other as 0 would run along its edge.
///
/// Percent strings are refused rather than accepted: `"30%"` of an
/// element and `"30%"` of the screen are the two things this form exists
/// to keep apart, and one spelling meaning both is how a caller ends up
/// measuring the display again.
pub(crate) fn parse_share(v: &Value, field: &str) -> Result<(f64, f64), ParseError> {
    if let Some(n) = v.as_f64() {
        return Ok((0.5, n));
    }
    if let Some(s) = v.as_str() {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: format!(
                "`over:` takes shares of the element's box as numbers — \
                 `{field}: 0.3` — not {s:?}. A percent string is the spelling \
                 for shares of the screen, which is `swipe: {{ from, to }}` \
                 without `over:`"
            ),
        });
    }
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: field.into(),
        reason: "expected a number (share along the axis) or `{x, y}`".into(),
    })?;
    nested_keys(map, field, "xy")?;
    let x = map
        .get(Value::String("x".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField(format!("{field}.x")))?;
    let y = map
        .get(Value::String("y".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField(format!("{field}.y")))?;
    Ok((x, y))
}

pub(crate) fn parse_xy(v: &Value, field: &str) -> Result<(f64, f64), ParseError> {
    // accept either "X%,Y%" string or { x, y } map
    if let Some(s) = v.as_str() {
        return parse_point(s);
    }
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: field.into(),
        reason: "expected string `X%,Y%` or `{x,y}` map".into(),
    })?;
    nested_keys(map, field, "xy")?;
    let x = map
        .get(Value::String("x".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField(format!("{field}.x")))?;
    let y = map
        .get(Value::String("y".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField(format!("{field}.y")))?;
    Ok((x, y))
}

/// Split a bounds verb's mapping into its selector and its own keys.
///
/// The selector keys go to [`visible_to_selector`] as they would for any
/// other verb, so `label`, `role`, modifiers and a fallback chain all
/// work here; the verb's own keys are taken out first. Every key is
/// checked against the union before anything is parsed, so a typo is
/// refused by name rather than by the selector parser guessing.
pub(crate) fn split_bounds_mapping<'a>(
    v: &'a Value,
    verb: &str,
    own: &[&str],
) -> Result<(Selector, &'a serde_norway::Mapping), ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: verb.into(),
        reason: format!(
            "expected a mapping with a selector and {}, got {v:?}",
            own.join(" / ")
        ),
    })?;
    let known: Vec<&str> = smix_verbs::SELECTOR_KEYS
        .iter()
        .copied()
        .chain(own.iter().copied())
        .collect();
    reject_unknown_keys(map, verb, verb, &known, smix_verbs::SELECTOR_REFUSED)?;
    let mut selector_part = map.clone();
    for k in own {
        selector_part.remove(Value::String((*k).into()));
    }
    Ok((selector_from_map(&selector_part, verb)?, map))
}

pub(crate) fn required_name(
    map: &serde_norway::Mapping,
    verb: &str,
    key: &str,
) -> Result<String, ParseError> {
    match get_spelled(map, key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
        Some(other) => Err(ParseError::InvalidValue {
            field: format!("{verb}.{key}"),
            reason: format!("expected a non-empty name, got {other:?}"),
        }),
        None => Err(ParseError::InvalidValue {
            field: format!("{verb}.{key}"),
            reason: format!("`{key}` is required: it is the name the two bounds verbs share"),
        }),
    }
}

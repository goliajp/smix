//! A selector mapping: which of its keys names the element, which narrow
//! it, and which may not stand together.

use super::*;

/// The keys that say what the element is, most specific first.
///
/// This order is the guides' own specificity doctrine — an id survives
/// copy edits and translation, a label survives copy edits, text
/// survives neither — and it decides which key becomes the base form
/// when a map names more than one. The others, and a `role`, become
/// constraints on the same node: a map naming two things matches the one
/// element that is both.
pub(crate) const BASE_KEYS_BY_SPECIFICITY: &[&str] = &["id", "label", "text"];

/// The keys that are each a way to find an element rather than something
/// it is. One of them is the whole selector: beside a base key, a `role` or
/// another of them, nobody would read it.
const FINDERS: &[&str] = &[
    "ocrText",
    "localizedText",
    "localized_text",
    "fallback",
    "anchored",
    "anchorRelative",
];

/// Two spellings of one key.
const ALIASES: &[[&str; 2]] = &[
    ["localizedText", "localized_text"],
    ["anchored", "anchorRelative"],
    ["nth", "index"],
];

/// The forms that resolve to a place or to a chain of selectors: they carry
/// no modifiers of their own, so nothing may sit beside them.
const STAND_ALONE: &[&str] = &["fallback", "anchored", "anchorRelative"];

fn invalid(field: &str, reason: String) -> ParseError {
    ParseError::InvalidValue {
        field: field.into(),
        reason,
    }
}

fn base_selector(
    map: &serde_norway::Mapping,
    key: &str,
    field: &str,
    modifiers: Modifiers,
) -> Result<Selector, ParseError> {
    Ok(match key {
        "id" => Selector::Id {
            id: required_str(map, field, "id")?.to_string(),
            modifiers,
        },
        "label" => Selector::Label {
            label: required_str(map, field, "label")?.to_string(),
            modifiers,
        },
        _ => Selector::Text {
            text: text_pattern_from(&map["text"], &format!("{field}.text"))?,
            modifiers,
        },
    })
}

fn role_selector(
    map: &serde_norway::Mapping,
    field: &str,
    modifiers: Modifiers,
) -> Result<Selector, ParseError> {
    Ok(Selector::Role {
        role: parse_role_yaml(&map["role"], field)?,
        name: parse_role_name_yaml(map, field)?,
        modifiers,
    })
}

/// Refuse the pairs of keys of which one would be read and the other
/// dropped.
fn keys_that_cannot_stand_together(
    map: &serde_norway::Mapping,
    field: &str,
    named: Option<&str>,
    finders: &[&str],
) -> Result<(), ParseError> {
    for pair in ALIASES {
        at_most_one(map, field, pair)?;
    }
    let has = |k: &str| get_spelled(map, k).is_some();
    if has("name") && !has("role") {
        return Err(invalid(
            field,
            "`name` narrows a `role` and is read beside `role` only; to name an element by what \
             it reads write `text:`"
                .into(),
        ));
    }
    if has("locales") && !has("ocrText") {
        return Err(invalid(
            field,
            "`locales` says which languages `ocrText` is read in; it goes beside `ocrText` and \
             names nothing by itself"
                .into(),
        ));
    }
    let twice = match (finders, named) {
        ([finder, ..], Some(named)) => Some((*finder, named)),
        ([first, second, ..], None) => Some((*second, *first)),
        ([] | [_], _) => None,
    };
    if let Some((finder, other)) = twice {
        return Err(invalid(
            field,
            format!(
                "`{finder}` is a way to find an element and `{other}` already names one, so \
                 `{finder}` would be dropped; to try one and then the other write \
                 `fallback: [ {{ {other}: … }}, {{ {finder}: … }} ]`"
            ),
        ));
    }
    for lead in STAND_ALONE {
        if has(lead) {
            with_lead(map, field, lead, &[])?;
        }
    }
    Ok(())
}

/// A selector mapping whose errors name where it sits.
pub(crate) fn selector_from_map(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<Selector, ParseError> {
    reject_unknown_selector_keys(map, field)?;
    let has = |k: &&str| get_spelled(map, k).is_some();
    let bases: Vec<&str> = BASE_KEYS_BY_SPECIFICITY
        .iter()
        .copied()
        .filter(has)
        .collect();
    let finders: Vec<&str> = FINDERS.iter().copied().filter(has).collect();
    let role = has(&"role");
    let named = bases.first().copied().or(role.then_some("role"));
    keys_that_cannot_stand_together(map, field, named, &finders)?;
    let mut modifiers = modifiers_from(map, field)?;
    if let Some((base, rest)) = bases.split_first() {
        for other in rest {
            let also = base_selector(map, other, field, Modifiers::default())?;
            modifiers.and.push(also);
        }
        if role {
            let also = role_selector(map, field, Modifiers::default())?;
            modifiers.and.push(also);
        }
        return base_selector(map, base, field, modifiers);
    }
    if role {
        return role_selector(map, field, modifiers);
    }
    let Some(finder) = finders.first().copied() else {
        return Err(invalid(
            field,
            "expected one of `text`, `id`, `label`, `role`, `ocrText`, `localizedText`, \
             `anchored` (alias `anchorRelative`), `fallback` keys"
                .into(),
        ));
    };
    let raw = get_spelled(map, finder).expect("filtered on it");
    let at = format!("{field}.{finder}");
    Ok(match finder {
        "ocrText" => {
            let (ocr_text, locales) = parse_ocr_text(raw, map, &at)?;
            Selector::OcrText {
                ocr_text,
                locales,
                modifiers,
            }
        }
        "localizedText" | "localized_text" => {
            let table = raw.as_mapping().ok_or_else(|| {
                invalid(
                    &at,
                    format!("expected a table of locale to text, got {raw:?}"),
                )
            })?;
            Selector::LocalizedText {
                localized_text: parse_localized_table(table, &at)?,
                modifiers,
            }
        }
        "fallback" => Selector::Fallback {
            fallback: parse_fallback_chain(raw, &at)?,
        },
        _ => {
            let (anchor, dx, dy) = parse_anchored(raw, &at)?;
            Selector::AnchorRelative {
                anchor: Box::new(anchor),
                dx,
                dy,
            }
        }
    })
}

/// A selector under `field` — a string, or a selector mapping — its errors
/// naming where it sits (`assertScreenshot.cropOn.id` rather than `id`).
pub(crate) fn selector_under(v: &Value, field: &str) -> Result<Selector, ParseError> {
    match v {
        Value::String(s) => {
            // With `SMIX_AUTO_OCR_FALLBACK=1` a bare string becomes
            // `fallback: [text, ocrText]`: the tree first, OCR (~500 ms)
            // when the tree is degraded. OCR does not read `A|B` as an
            // alternation, so a top-level `|` splits into one `OcrText`
            // per alternative after the single regex text tier
            // (`[A|B]` classes and `\|` escapes are not split). An empty
            // string is not lifted; validators reject it downstream.
            if auto_ocr_fallback_enabled() && !s.is_empty() {
                let text_layer = Selector::Text {
                    text: text_to_pattern(s),
                    modifiers: Modifiers::default(),
                };
                let mut fallback = Vec::with_capacity(4);
                fallback.push(text_layer);
                for alt in split_top_level_pipe(s) {
                    fallback.push(Selector::OcrText {
                        ocr_text: alt.to_string(),
                        locales: Vec::new(),
                        modifiers: Modifiers::default(),
                    });
                }
                return Ok(Selector::Fallback { fallback });
            }
            Ok(Selector::Text {
                text: text_to_pattern(s),
                modifiers: Modifiers::default(),
            })
        }
        Value::Mapping(map) => selector_from_map(map, field),
        other => Err(invalid(
            field,
            format!("expected string or map, got {other:?}"),
        )),
    }
}

/// Convert a selector value (a string, or a map of selector keys) into a
/// [`Selector`]. Every verb that takes a selector resolves it through the
/// same reader, so a two-key map cannot mean one thing on one verb and
/// another on the next.
///
/// # Errors
///
/// [`ParseError::InvalidValue`] for neither a string nor such a map, and
/// for a map with a key that would be dropped.
pub fn visible_to_selector(v: &Value) -> Result<Selector, ParseError> {
    selector_under(v, "selector")
}

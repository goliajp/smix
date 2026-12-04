//! The keys a selector map may hold, and the refusal of the ones it may not.

use super::*;

/// Read the spatial / positional modifiers that may sit beside a
/// selector key in a mapping.
///
/// Every arm of [`visible_to_selector`] built `Modifiers::default()`,
/// and `parse_tap_on` read one modifier under a spelling the guide does
/// not use, so a documented `below:` parsed cleanly and resolved as if
/// absent — widening the match instead of narrowing it, which cannot
/// fail loudly. One reader, used by both paths.
/// The base selector keys, most specific first.
///
/// This order is the guides' own specificity doctrine — an id survives
/// copy edits and translation, a label survives copy edits, text
/// survives neither — and it decides which key becomes the base form
/// when a map names more than one.
pub(crate) const BASE_KEYS_BY_SPECIFICITY: &[&str] = &["id", "label", "text"];

/// Fold every base key that is *not* the chosen base into
/// `modifiers.and`, so a map naming two things matches the one element
/// that is both.
///
/// Without it `{ id: X, text: Y }` parsed to `Text { Y }`, and the id was
/// read by nobody.
///
/// Only the keys this understands are folded. `role`, `point`,
/// `anchored`, `fallback` and the rest keep their existing single-form
/// handling: `role` + `name` is one form spelled with two keys, and the
/// others are not things an element is *also* — they are how it is
/// found.
pub(crate) fn fold_secondary_bases(
    map: &serde_norway::Mapping,
    chosen: &str,
    field: &str,
    modifiers: &mut Modifiers,
) -> Result<(), ParseError> {
    for key in BASE_KEYS_BY_SPECIFICITY {
        if *key == chosen {
            continue;
        }
        let Some(raw) = map.get(Value::String((*key).into())) else {
            continue;
        };
        let sub = match *key {
            "id" => raw.as_str().map(|id| Selector::Id {
                id: id.to_string(),
                modifiers: Modifiers::default(),
            }),
            "label" => raw.as_str().map(|l| Selector::Label {
                label: l.to_string(),
                modifiers: Modifiers::default(),
            }),
            "text" => match text_pattern_from(raw, &format!("{field}.{key}")) {
                Some(pattern) => Some(Selector::Text {
                    text: pattern?,
                    modifiers: Modifiers::default(),
                }),
                None => None,
            },
            _ => None,
        };
        if let Some(sub) = sub {
            modifiers.and.push(sub);
        }
    }
    Ok(())
}

/// Which base key a map should be built from: the most specific one it
/// carries, or `None` when it carries none of them.
pub(crate) fn chosen_base<'a>(map: &serde_norway::Mapping) -> Option<&'a str> {
    BASE_KEYS_BY_SPECIFICITY
        .iter()
        .copied()
        .find(|k| map.contains_key(Value::String((*k).into())))
}

pub(crate) fn reject_unknown_selector_keys(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<(), ParseError> {
    reject_unknown_keys(map, field, "selector", smix_verbs::SELECTOR_KEYS, &[])
}

/// A mapping key as a yaml author typed it. YAML 1.2 reads a bare
/// `true:` as a boolean key and `1:` as a number, so a check that only
/// looks at string keys walks straight past them — which is how a
/// selector's `true: x` used to be ignored without a word.
pub(crate) fn key_spelling(key: &Value) -> String {
    match key {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => format!("{other:?}"),
    }
}

/// The value under the key spelled `name`, whatever yaml type the key
/// was read as.
pub(crate) fn get_spelled<'a>(map: &'a serde_norway::Mapping, name: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(k, _)| key_spelling(k) == name)
        .map(|(_, v)| v)
}

/// Refuse every key of `map` that is not in `known`. `refused` names keys
/// that exist elsewhere (maestro) but that smix deliberately does not
/// take, each with the reason given instead of "unknown".
pub(crate) fn reject_unknown_keys(
    map: &serde_norway::Mapping,
    field: &str,
    what: &str,
    known: &[&str],
    refused: &[(&str, &str)],
) -> Result<(), ParseError> {
    for key in map.keys() {
        let k = key_spelling(key);
        if known.contains(&k.as_str()) {
            continue;
        }
        let reason = match refused.iter().find(|(name, _)| *name == k) {
            Some((_, why)) => format!("`{k}`: {why}"),
            None => format!("unknown key `{k}`; {what} keys are {}", known.join(", ")),
        };
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason,
        });
    }
    Ok(())
}

/// A selector nested under `field`, its errors naming where it sits
/// (`assertScreenshot.cropOn.id` rather than `id`).
pub(crate) fn selector_under(v: &Value, field: &str) -> Result<Selector, ParseError> {
    visible_to_selector(v).map_err(|e| match e {
        ParseError::InvalidValue {
            field: inner,
            reason,
        } => ParseError::InvalidValue {
            field: format!("{field}.{inner}"),
            reason,
        },
        other => other,
    })
}

/// Convert a `visible:` value (scalar string or map with a selector
/// sub-key) into a [`Selector`].
///
/// Map keys: `text`, `id`, `label`, `role` (+ `name:`), `ocrText`,
/// `localized_text`, `fallback`. Every verb that takes a selector
/// resolves it here, so narrowing the set drops forms from all of them.
///
/// # Errors
///
/// [`ParseError::InvalidValue`] for neither a string nor such a map.
pub fn visible_to_selector(v: &Value) -> Result<Selector, ParseError> {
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
        Value::Mapping(map) => {
            reject_unknown_selector_keys(map, "selector")?;
            let mut modifiers = modifiers_from(map, "selector")?;
            // A map naming two base keys is a conjunction. The base is
            // the most specific one; the rest ride along as constraints
            // on the same node. Done before the chain below so the
            // chain's own order stops deciding which half survives.
            if let Some(base) = chosen_base(map) {
                fold_secondary_bases(map, base, "selector", &mut modifiers)?;
                if base == "id"
                    && let Some(id) = map.get(Value::String("id".into())).and_then(Value::as_str)
                {
                    return Ok(Selector::Id {
                        id: id.to_string(),
                        modifiers,
                    });
                }
                if base == "label"
                    && let Some(l) = map
                        .get(Value::String("label".into()))
                        .and_then(Value::as_str)
                {
                    return Ok(Selector::Label {
                        label: l.to_string(),
                        modifiers,
                    });
                }
            }
            let modifiers = modifiers;
            if let Some(raw) = map.get(Value::String("text".into()))
                && let Some(pattern) = text_pattern_from(raw, "selector.text")
            {
                return Ok(Selector::Text {
                    text: pattern?,
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(id) = map.get(Value::String("id".into())).and_then(Value::as_str) {
                return Ok(Selector::Id {
                    id: id.to_string(),
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(label) = map
                .get(Value::String("label".into()))
                .and_then(Value::as_str)
            {
                return Ok(Selector::Label {
                    label: label.to_string(),
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(role_raw) = map.get(Value::String("role".into())) {
                let role = parse_role_yaml(role_raw, "visible")?;
                let name = parse_role_name_yaml(map, "visible")?;
                return Ok(Selector::Role {
                    role,
                    name,
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(raw) = map.get(Value::String("ocrText".into())) {
                let (text, locales) = parse_ocr_text(raw, "visible.ocrText")?;
                return Ok(Selector::OcrText {
                    ocr_text: text,
                    locales,
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(loc_map) = map
                .get(Value::String("localizedText".into()))
                .or_else(|| map.get(Value::String("localized_text".into())))
                .and_then(Value::as_mapping)
            {
                let table = parse_localized_table(loc_map, "visible.localized_text")?;
                return Ok(Selector::LocalizedText {
                    localized_text: table,
                    modifiers: modifiers.clone(),
                });
            }
            if let Some(raw) = map.get(Value::String("fallback".into())) {
                let chain = parse_fallback_chain(raw, "visible.fallback")?;
                return Ok(Selector::Fallback { fallback: chain });
            }
            // `anchored:` parsed inside a fallback chain and nowhere
            // else, so the same spelling was writable in `tapOn`'s
            // chain and a parse error in `doubleTapOn` — which form you
            // may write depended on which verb you were writing, and
            // nothing said so. Parsing is uniform now; whether a verb
            // reads the form is decided in `selector_support`, once,
            // and refused there by name.
            if let Some(raw) = map
                .get(Value::String("anchored".into()))
                .or_else(|| map.get(Value::String("anchorRelative".into())))
            {
                let (anchor, dx, dy) = parse_anchored(raw, "visible.anchored")?;
                return Ok(Selector::AnchorRelative {
                    anchor: Box::new(anchor),
                    dx,
                    dy,
                });
            }
            Err(ParseError::InvalidValue {
                field: "visible".into(),
                reason: "expected one of `text`, `id`, `label`, `role`, `ocrText`, `localizedText`, `anchored` (alias `anchorRelative`), `fallback` keys".into(),
            })
        }
        other => Err(ParseError::InvalidValue {
            field: "visible".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

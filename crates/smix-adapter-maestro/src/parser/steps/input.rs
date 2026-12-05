//! Typing, keys, back, and the clipboard.

use crate::parser::*;

/// `back`, bare or with maestro's `{ label, optional }`. A mapping used
/// to be accepted and dropped whole, so `optional: true` on a back read
/// as written and changed nothing.
pub(crate) fn parse_back(value: &Value) -> Result<Step, ParseError> {
    match value {
        Value::Null => Ok(Step::Back(BlockOptions::default())),
        Value::Mapping(map) => {
            reject_unknown_keys(map, "back", "back", &["label", "optional"], &[])?;
            Ok(Step::Back(parse_block_options(map, "back")?))
        }
        other => Err(ParseError::InvalidValue {
            field: "back".into(),
            reason: format!("expected nothing or a mapping of label / optional, got {other:?}"),
        }),
    }
}

pub(crate) fn parse_input_text(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::InputText(s.clone())),
        // yaml `inputText: 12345` — coerce non-string scalars
        Value::Number(n) => Ok(Step::InputText(n.to_string())),
        // Targeted form: `inputText: { id: <target>, text: <input> }`.
        // The SDK's fill(selector) predates this wiring — the guides
        // documented the form long before the parser accepted it.
        Value::Mapping(map) if map.contains_key(Value::String("secret".into())) => {
            parse_input_secret(map)
        }
        Value::Mapping(map) => {
            let text = map
                .get(Value::String("text".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::InvalidValue {
                    field: "inputText".into(),
                    reason: "mapping form requires `text:` (what to type) or `secret:` \
                             (the environment variable holding it)"
                        .into(),
                })?;
            // Everything but `text:` names the target, and `text:` is
            // the value — which is why this used to accept `id:` and
            // nothing else. The narrow rule was right about the
            // ambiguity and wrong about the remedy: a field addressed
            // by label, role, OCR or a fallback chain simply could not
            // be typed into, and the verb table said otherwise.
            let set = input_method(map)?;
            let mut target = serde_norway::Mapping::new();
            for (key, value) in map {
                if matches!(key.as_str(), Some("text" | "method")) {
                    continue;
                }
                target.insert(key.clone(), value.clone());
            }
            if set {
                // Setting needs no target: without one it goes to the
                // focused field, as the scalar form types there.
                let selector = if target.is_empty() {
                    None
                } else {
                    Some(visible_to_selector(&Value::Mapping(target))?)
                };
                return Ok(Step::SetText(crate::SetTextArgs {
                    selector,
                    text: text.to_string(),
                }));
            }
            if target.is_empty() {
                return Err(ParseError::InvalidValue {
                    field: "inputText".into(),
                    reason: "mapping form needs a target beside `text:` — `id:`, \
                             `label:`, `role:`, `ocrText:` or a `fallback:` chain. \
                             For the focused field use the scalar form. (`text:` \
                             is what to type here, so it cannot also name the \
                             element.)"
                        .into(),
                });
            }
            Ok(Step::InputTextInto(crate::InputTextIntoArgs {
                selector: visible_to_selector(&Value::Mapping(target))?,
                text: text.to_string(),
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "inputText".into(),
            reason: format!("expected scalar or {{id, text}} mapping, got {other:?}"),
        }),
    }
}

/// `inputText: { secret: ENV, id: …?, method: setText? }`: the value is
/// named, not written, so it never enters the flow.
pub(crate) fn parse_input_secret(map: &serde_norway::Mapping) -> Result<Step, ParseError> {
    if map.contains_key(Value::String("text".into())) {
        return Err(ParseError::InvalidValue {
            field: "inputText".into(),
            reason: "give `text:` or `secret:`, not both: `secret:` names the environment \
                     variable that holds what to type"
                .into(),
        });
    }
    let env = map
        .get(Value::String("secret".into()))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .ok_or_else(|| ParseError::InvalidValue {
            field: "inputText.secret".into(),
            reason: "expected the name of an environment variable, like E2E_PASSWORD — \
                     the value itself is never written in a flow"
                .into(),
        })?
        .to_string();
    let set = input_method(map)?;
    let mut target = serde_norway::Mapping::new();
    for (key, value) in map {
        if matches!(key.as_str(), Some("secret" | "method")) {
            continue;
        }
        target.insert(key.clone(), value.clone());
    }
    let selector = if target.is_empty() {
        None
    } else {
        Some(visible_to_selector(&Value::Mapping(target))?)
    };
    Ok(Step::InputSecret(crate::InputSecretArgs {
        selector,
        env,
        set,
    }))
}

/// Whether `inputText`'s `method:` asks for the text to be set rather
/// than typed. Absent means typed.
pub(crate) fn input_method(map: &serde_norway::Mapping) -> Result<bool, ParseError> {
    match map.get(Value::String("method".into())) {
        None => Ok(false),
        Some(v) => match v.as_str() {
            Some("type") => Ok(false),
            Some("setText") => Ok(true),
            _ => Err(ParseError::InvalidValue {
                field: "inputText.method".into(),
                reason: format!(
                    "expected `type` (through the keyboard, the default) or `setText` \
                     (put in the field without it), got {v:?}"
                ),
            }),
        },
    }
}

pub(crate) fn parse_press_key(v: &Value) -> Result<Step, ParseError> {
    if let Some(map) = v.as_mapping() {
        // `pressKey: { key, until, within?, retries? }`
        reject_unknown_keys(
            map,
            "pressKey",
            "pressKey",
            &["key", "until", "within", "retries"],
            &[],
        )?;
        let key = map
            .get(Value::String("key".into()))
            .ok_or_else(|| ParseError::InvalidValue {
                field: "pressKey.key".into(),
                reason: "the mapping form names the key with `key:`".into(),
            })?;
        let action = parse_press_key(key)?;
        return crate::until_effect::wrap("pressKey", action, map);
    }
    let s = v.as_str().ok_or_else(|| ParseError::InvalidValue {
        field: "pressKey".into(),
        reason: "expected a string".into(),
    })?;
    if s.contains('+') {
        return s
            .parse::<smix_input::KeyCombo>()
            .map(Step::PressKeyCombo)
            .map_err(|reason| ParseError::InvalidValue {
                field: "pressKey".into(),
                reason,
            });
    }
    smix_sdk::KeyName::from_name(s)
        .map(Step::PressKey)
        .map_err(|e| ParseError::InvalidValue {
            field: "pressKey".into(),
            reason: e.to_string(),
        })
}

pub(crate) fn parse_erase_text(v: &Value) -> Result<Step, ParseError> {
    // Bare `- eraseText` is maestro's own spelling: erase 50 characters
    // (maestro's documented default). Only the explicit-count form
    // parsed here until the codemod roundtrip stopped skipping
    // spellings the parser rejects.
    if v.is_null() {
        return Ok(Step::EraseText(50));
    }
    let n = v.as_u64().ok_or_else(|| ParseError::InvalidValue {
        field: "eraseText".into(),
        reason: "expected an unsigned integer or the bare form".into(),
    })?;
    Ok(Step::EraseText(n as u32))
}

// SetClipboard accepts a string literal, which may contain `${expr}`
// templates; the runtime's `expand_template` calls the expression
// engine to substitute them.
pub(crate) fn parse_set_clipboard(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::SetClipboard(s.clone())),
        other => Err(ParseError::InvalidValue {
            field: "setClipboard".into(),
            reason: format!("expected string, got {other:?}"),
        }),
    }
}

// PasteText has two forms: bare `- pasteText` (None) and
// `pasteText: "literal"` (Some). The literal may contain `${expr}`
// templates, which the runtime's expand_template handles.
pub(crate) fn parse_paste_text(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::Null => Ok(Step::PasteText(crate::PasteTextArgs { text: None })),
        Value::String(s) => Ok(Step::PasteText(crate::PasteTextArgs {
            text: Some(s.clone()),
        })),
        other => Err(ParseError::InvalidValue {
            field: "pasteText".into(),
            reason: format!("expected null or string, got {other:?}"),
        }),
    }
}

// CopyTextFrom uses the same selector-extraction pattern as
// assertVisible / tapOn.
pub(crate) fn parse_copy_text_from(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => visible_to_selector(v)?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "copyTextFrom".into(),
                reason: format!("expected string or map, got {other:?}"),
            });
        }
    };
    Ok(Step::CopyTextFrom(crate::CopyTextFromArgs { selector }))
}

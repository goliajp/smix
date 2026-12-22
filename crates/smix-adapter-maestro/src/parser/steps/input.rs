//! Typing, keys, back, and the clipboard.

use crate::parser::*;

/// `back`, bare or with maestro's `{ label, optional }`. A mapping used
/// to be accepted and dropped whole, so `optional: true` on a back read
/// as written and changed nothing.
pub(crate) fn parse_back(value: &Value) -> Result<Step, ParseError> {
    match value {
        Value::Null => Ok(Step::Back(BlockOptions::default())),
        Value::Mapping(map) => Ok(Step::Back(parse_block_options(map, "back")?)),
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
        Value::Mapping(map) => parse_input_mapping(map),
        other => Err(ParseError::InvalidValue {
            field: "inputText".into(),
            reason: format!("expected scalar or {{id, text}} mapping, got {other:?}"),
        }),
    }
}

fn parse_input_mapping(map: &serde_norway::Mapping) -> Result<Step, ParseError> {
    needs_its_form(map, "inputText", &[("secret", &["readsSecret"])])?;
    let text =
        typing_scalar(map, "inputText", "text")?.ok_or_else(|| ParseError::InvalidValue {
            field: "inputText".into(),
            reason: "mapping form requires `text:` (what to type) or `secret:` \
                 (the environment variable holding it)"
                .into(),
        })?;
    let reads = typing_scalar(map, "inputText", "reads")?;
    let (set, force_key_events) = how_typed(map)?;
    let selector = typing_selector(map, &["text", "method", "reads", FORCE_KEY_EVENTS])?;
    if set {
        return Ok(Step::SetText(crate::SetTextArgs {
            selector,
            text,
            reads,
        }));
    }
    let selector = match selector {
        Some(selector) => selector,
        None if reads.is_some() || force_key_events => smix_sdk::focused(),
        None => {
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
    };
    Ok(Step::InputTextInto(crate::InputTextIntoArgs {
        selector,
        text,
        reads,
        force_key_events,
    }))
}

fn typing_scalar(
    map: &serde_norway::Mapping,
    verb: &str,
    key: &str,
) -> Result<Option<String>, ParseError> {
    match get_spelled(map, key) {
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        _ => Ok(opt_str(map, verb, key)?.map(str::to_string)),
    }
}

fn typing_selector(
    map: &serde_norway::Mapping,
    own_keys: &[&str],
) -> Result<Option<Selector>, ParseError> {
    let target: serde_norway::Mapping = map
        .iter()
        .filter(|(key, _)| !key.as_str().is_some_and(|s| own_keys.contains(&s)))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    (!target.is_empty())
        .then(|| selector_from_map(&target, "inputText"))
        .transpose()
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
    if map.contains_key(Value::String("reads".into())) {
        return Err(ParseError::InvalidValue {
            field: "inputText.reads".into(),
            reason: "the field's reading is a secret too: name its variable with readsSecret"
                .into(),
        });
    }
    let env = typing_env(map, "secret")?
        .ok_or_else(|| ParseError::MissingField("inputText.secret".into()))?;
    let reads_secret = typing_env(map, "readsSecret")?;
    let (set, force_key_events) = how_typed(map)?;
    let own_keys = ["secret", "method", "readsSecret", FORCE_KEY_EVENTS];
    let selector = typing_selector(map, &own_keys)?;
    Ok(Step::InputSecret(crate::InputSecretArgs {
        selector,
        env,
        reads_secret,
        set,
        force_key_events,
    }))
}

fn typing_env(map: &serde_norway::Mapping, key: &str) -> Result<Option<String>, ParseError> {
    let Some(value) = map.get(Value::String(key.into())) else {
        return Ok(None);
    };
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(|s| Some(s.to_string()))
        .ok_or_else(|| ParseError::InvalidValue {
            field: format!("inputText.{key}"),
            reason: "expected the name of an environment variable, like E2E_PASSWORD — \
                     the value itself is never written in a flow"
                .into(),
        })
}

const FORCE_KEY_EVENTS: &str = "forceKeyEvents";

/// Whether an `inputText` mapping sets its text without the keyboard, and
/// whether it forces its keys.
fn how_typed(map: &serde_norway::Mapping) -> Result<(bool, bool), ParseError> {
    let set = input_method(map)?;
    let forced = opt_bool(map, "inputText", FORCE_KEY_EVENTS)?;
    if set && forced.is_some() {
        return Err(ParseError::InvalidValue {
            field: "inputText.forceKeyEvents".into(),
            reason: "give `forceKeyEvents` or `method: setText`, not both: `setText` puts the \
                     text in without the keyboard, so there are no key events to send"
                .into(),
        });
    }
    Ok((set, forced == Some(true)))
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

pub(crate) fn parse_paste_text(v: &Value) -> Result<Step, ParseError> {
    let (text, reads, force_key_events) = match v {
        Value::Null => (None, None, false),
        Value::String(s) => (Some(s.clone()), None, false),
        Value::Mapping(map) => {
            let text = typing_scalar(map, "pasteText", "text")?
                .ok_or_else(|| ParseError::MissingField("pasteText.text".into()))?;
            let reads = typing_scalar(map, "pasteText", "reads")?;
            let forced = opt_bool(map, "pasteText", FORCE_KEY_EVENTS)? == Some(true);
            if reads.is_none() && !forced {
                return Err(ParseError::MissingField("pasteText.reads".into()));
            }
            (Some(text), reads, forced)
        }
        other => {
            return Err(ParseError::InvalidValue {
                field: "pasteText".into(),
                reason: format!(
                    "expected null, a string, or a mapping of text with reads or \
                     forceKeyEvents, got {other:?}"
                ),
            });
        }
    };
    Ok(Step::PasteText(crate::PasteTextArgs {
        text,
        reads,
        force_key_events,
    }))
}

// CopyTextFrom uses the same selector-extraction pattern as
// assertVisible / tapOn.
pub(crate) fn parse_copy_text_from(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => selector_under(v, "copyTextFrom")?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "copyTextFrom".into(),
                reason: format!("expected string or map, got {other:?}"),
            });
        }
    };
    Ok(Step::CopyTextFrom(crate::CopyTextFromArgs { selector }))
}

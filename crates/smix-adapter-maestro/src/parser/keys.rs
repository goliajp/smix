//! Every mapping of a flow is checked here: each key is one the parser
//! reads, one it refuses by name, or unknown.

use super::*;
use smix_verbs::{Keys, VerbKeys};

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
/// that exist elsewhere (maestro, another verb) but that smix does not
/// take here, each with what to write instead of "unknown".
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

/// A nested mapping, held to its row in `smix_verbs::NESTED`.
pub(crate) fn nested_keys(
    map: &serde_norway::Mapping,
    field: &str,
    name: &str,
) -> Result<(), ParseError> {
    let row = smix_verbs::nested_keys(name).expect("a nested mapping is read through its row");
    reject_unknown_keys(map, field, field, row.keys, row.refused)
}

pub(crate) fn reject_unknown_selector_keys(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<(), ParseError> {
    reject_unknown_keys(
        map,
        field,
        "selector",
        smix_verbs::SELECTOR_KEYS,
        smix_verbs::SELECTOR_REFUSED,
    )
}

/// Refuse a mapping that gives more than one of `keys`: each says the same
/// thing, so all but one would be dropped.
pub(crate) fn at_most_one(
    map: &serde_norway::Mapping,
    field: &str,
    keys: &[&str],
) -> Result<(), ParseError> {
    let given: Vec<&str> = keys
        .iter()
        .copied()
        .filter(|k| get_spelled(map, k).is_some())
        .collect();
    if given.len() > 1 {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: format!(
                "give one of {}, not {}: only one of them would be read",
                keys.join(" / "),
                given.join(" and ")
            ),
        });
    }
    Ok(())
}

/// With `lead` in the mapping only `beside` is read with it; refuse any
/// other key rather than drop it.
pub(crate) fn with_lead(
    map: &serde_norway::Mapping,
    field: &str,
    lead: &str,
    beside: &[&str],
) -> Result<(), ParseError> {
    for key in map.keys() {
        let k = key_spelling(key);
        if k != lead && !beside.contains(&k.as_str()) {
            let read = match beside {
                [] => "nothing".to_string(),
                keys => keys.join(", "),
            };
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!(
                    "`{k}` does not go with `{lead}`: beside `{lead}` this step reads {read}, \
                     so `{k}` would be dropped"
                ),
            });
        }
    }
    Ok(())
}

/// A key read only beside the key that picks a form (`window` beside
/// `signal`), found in a mapping with none of them.
pub(crate) fn needs_its_form(
    map: &serde_norway::Mapping,
    field: &str,
    forms: &[(&str, &[&str])],
) -> Result<(), ParseError> {
    for key in map.keys() {
        let k = key_spelling(key);
        let leads: Vec<&str> = forms
            .iter()
            .filter(|(_, keys)| keys.contains(&k.as_str()))
            .map(|(lead, _)| *lead)
            .collect();
        if !leads.is_empty() {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!(
                    "`{k}` is read beside {} and this step has none of them, so `{k}` would \
                     be dropped",
                    leads.join(" / ")
                ),
            });
        }
    }
    Ok(())
}

/// What a verb takes, for a refusal of a form it does not: its own
/// sentence, or the forms of its row.
fn what_it_takes(row: &VerbKeys) -> String {
    if !row.takes.is_empty() {
        return row.takes.to_string();
    }
    let forms: Vec<String> = row
        .forms()
        .into_iter()
        .map(|form| match form {
            "nothing" => "no value".to_string(),
            "scalar" => "a string or number".to_string(),
            "list" => "a list".to_string(),
            "selector" => "a selector mapping".to_string(),
            "open" => "a mapping".to_string(),
            _ => format!("a mapping of {}", row.own().join(", ")),
        })
        .collect();
    format!("it takes {}", forms.join(", or "))
}

/// Check a step's value against its verb's row before the verb's parser
/// sees it: a form the row does not list is refused, and a mapping's keys
/// are each read, refused by name, or unknown. `written` is the verb as the
/// flow spells it.
pub(crate) fn check_value(row: &VerbKeys, written: &str, value: &Value) -> Result<(), ParseError> {
    let invalid = |reason: String| ParseError::InvalidValue {
        field: written.into(),
        reason,
    };
    let (taken, form) = match value {
        Value::Mapping(map) => return check_mapping(row, written, map),
        Value::Null => (row.bare, "needs a value".to_string()),
        _ if row.takes_nothing() => (false, format!("takes no value, got {value:?}")),
        Value::Sequence(_) => (row.list, format!("does not take a list, got {value:?}")),
        _ => (row.scalar, format!("does not take a scalar, got {value:?}")),
    };
    if taken {
        return Ok(());
    }
    Err(invalid(format!("{form}: {}", what_it_takes(row))))
}

fn check_mapping(
    row: &VerbKeys,
    written: &str,
    map: &serde_norway::Mapping,
) -> Result<(), ParseError> {
    match row.keys {
        Keys::Open(_) => Ok(()),
        Keys::Only(_) | Keys::Selector(_) => {
            reject_unknown_keys(map, written, written, &row.known(), &row.refusals())
        }
        // an empty mapping on a verb that may stand bare says nothing
        Keys::None if map.is_empty() && row.bare => Ok(()),
        Keys::None => {
            let refused = row.refusals();
            let named = map.keys().map(key_spelling).find_map(|k| {
                let (_, why) = refused.iter().find(|(name, _)| *name == k)?;
                Some(format!("`{k}`: {why}"))
            });
            let form = if row.takes_nothing() {
                "takes no value"
            } else {
                "does not take a mapping"
            };
            Err(ParseError::InvalidValue {
                field: written.into(),
                reason: named.unwrap_or_else(|| {
                    format!(
                        "{form}, got {:?}: {}",
                        Value::Mapping(map.clone()),
                        what_it_takes(row)
                    )
                }),
            })
        }
    }
}

/// Split a verb's mapping into its selector and the mapping itself, the
/// verb's own keys (its row's) taken out of the selector's part first.
pub(crate) fn selector_beside_own<'a>(
    v: &'a Value,
    verb: &str,
) -> Result<(Selector, &'a serde_norway::Mapping), ParseError> {
    let own = smix_verbs::verb_keys(verb)
        .expect("a verb's parser is reached only through its row")
        .own();
    split_bounds_mapping(v, verb, own)
}

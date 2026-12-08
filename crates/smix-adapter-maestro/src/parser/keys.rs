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

/// A nested mapping that takes exactly `known`.
pub(crate) fn only_keys(
    map: &serde_norway::Mapping,
    field: &str,
    known: &[&str],
) -> Result<(), ParseError> {
    reject_unknown_keys(map, field, field, known, &[])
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
    )?;
    locales_go_with_ocr(map, field)
}

/// `locales` is read beside `ocrText` and by nothing else.
pub(crate) fn locales_go_with_ocr(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<(), ParseError> {
    if get_spelled(map, "locales").is_some() && get_spelled(map, "ocrText").is_none() {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: "`locales` says which languages `ocrText` is read in; it goes beside \
                     `ocrText` and names nothing by itself"
                .into(),
        });
    }
    Ok(())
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

/// Check a step's value against its verb's row before the verb's parser
/// sees it: a verb that takes nothing refuses a value, a verb with no
/// mapping form refuses a mapping, and a mapping's keys are each read,
/// refused by name, or unknown.
pub(crate) fn check_value(row: &VerbKeys, value: &Value) -> Result<(), ParseError> {
    let invalid = |reason: String| ParseError::InvalidValue {
        field: row.verb.into(),
        reason,
    };
    let empty = value
        .as_mapping()
        .is_some_and(serde_norway::Mapping::is_empty);
    if row.takes_nothing() {
        return match value {
            Value::Null => Ok(()),
            _ if empty => Ok(()),
            other => Err(invalid(format!(
                "takes no value, got {other:?}: {}",
                row.takes
            ))),
        };
    }
    let Value::Mapping(map) = value else {
        return Ok(());
    };
    match row.keys {
        Keys::None => Err(invalid(format!(
            "does not take a mapping, got {value:?}: {}",
            row.takes
        ))),
        Keys::Open(_) => Ok(()),
        Keys::Only(_) | Keys::Selector(_) => {
            reject_unknown_keys(map, row.verb, row.verb, &row.known(), &row.refusals())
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

/// What the parser reads, one line a group, for a scan to compare with the
/// reference: `HEADER`, `SELECTOR`, `STEP` and one `VERB <name>` per
/// dispatched verb, each followed by ` | takes …`, ` | key …` and
/// ` | refused …` for the parts it has.
#[doc(hidden)]
pub fn describe_keys() -> Vec<String> {
    let line = |group: String, parts: &[(&str, &[&str])]| {
        let mut out = group;
        for (kind, names) in parts.iter().filter(|(_, names)| !names.is_empty()) {
            out.push_str(&format!(" | {kind} {}", names.join(" ")));
        }
        out
    };
    let names = |refused: &[smix_verbs::Refusal]| -> Vec<&'static str> {
        refused.iter().map(|(k, _)| *k).collect()
    };
    let mut out = vec![
        line(
            "HEADER".into(),
            &[
                ("key", smix_verbs::HEADER_KEYS),
                ("refused", &names(smix_verbs::HEADER_REFUSED)),
            ],
        ),
        line(
            "SELECTOR".into(),
            &[
                ("key", smix_verbs::SELECTOR_KEYS),
                ("refused", &names(smix_verbs::SELECTOR_REFUSED)),
            ],
        ),
        line(
            "STEP".into(),
            &[("refused", &names(smix_verbs::STEP_REFUSED))],
        ),
    ];
    for verb in dispatched_verbs() {
        let row = smix_verbs::verb_keys(verb).expect("dispatch_step refuses a verb with no row");
        let forms = [
            (row.bare, "nothing"),
            (row.scalar, "scalar"),
            (row.list, "list"),
        ];
        let mut takes: Vec<&str> = forms.iter().filter(|f| f.0).map(|f| f.1).collect();
        match row.keys {
            Keys::None => {}
            Keys::Only(_) => takes.push("mapping"),
            Keys::Selector(_) => takes.push("selector"),
            Keys::Open(_) => takes.push("open"),
        }
        out.push(line(
            format!("VERB {verb}"),
            &[
                ("takes", &takes),
                ("key", row.own()),
                ("refused", &names(row.refused)),
            ],
        ));
    }
    out
}

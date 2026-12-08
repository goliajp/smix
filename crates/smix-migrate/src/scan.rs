//! The keys of a flow the parser will refuse, found while the user still
//! holds the file.
//!
//! Read from the rows the parser reads (`smix_verbs::VERB_KEYS`, the header
//! and selector lists), so a refusal predicted here is the parser's own,
//! sentence included.

use serde_norway::Value;
use smix_verbs::{HEADER_KEYS, HEADER_REFUSED, Keys, Refusal, SELECTOR_KEYS, SELECTOR_REFUSED};

use crate::{MigrateReport, RefusedKey};

/// Keys whose value is a list of steps.
const STEP_LISTS: &[&str] = &["commands", "during"];
/// Keys whose value is a selector.
const SELECTORS: &[&str] = &[
    "near",
    "below",
    "above",
    "leftOf",
    "rightOf",
    "inside",
    "ancestor",
    "visible",
    "notVisible",
    "shown",
    "element",
    "over",
    "on",
    "cropOn",
    "anchor",
];
/// Keys whose value is a selector, a list of them, or a `point` standing
/// in for one.
const SELECTORS_OR_POINT: &[&str] = &["fallback", "from", "to"];
/// The nested mappings (rows of `smix_verbs::NESTED`) whose keys this scan
/// holds to their row. The others sit under a key that elsewhere holds a
/// selector (`from`, `to`, `text`), which only the parser can tell apart.
const NESTED_HELD: &[&str] = &["condition", "until", "anchored"];

/// What `label` beside another naming key does on a verb that takes a
/// selector. maestro reads it as a note on the step; the parser accepts
/// it, as part of the selector.
pub const LABEL_NAMES_THE_ELEMENT: &str = "where a selector goes `label` is the element's \
    accessibility label, so beside `id` or `text` the step looks for an element that has both; \
    if it was maestro's note on the step, keep it as a `#` comment instead";

pub(super) fn scan(docs: &[Value], report: &mut MigrateReport) {
    for (i, doc) in docs.iter().enumerate() {
        match doc {
            Value::Mapping(header) if i == 0 => {
                for (key, value) in header {
                    let Some(key) = key.as_str() else { continue };
                    if key == "steps" {
                        steps(value, report);
                    } else if !HEADER_KEYS.contains(&key) {
                        note(report, "header", key, HEADER_REFUSED);
                    }
                }
            }
            other => steps(other, report),
        }
    }
}

/// Record a key the parser refuses at `place`: always by name, and with
/// its sentence when `refused` has one for it.
fn note(report: &mut MigrateReport, place: &str, key: &str, refused: &[Refusal]) {
    if let Some((_, why)) = refused.iter().find(|(k, _)| *k == key) {
        report.refused_keys.push(RefusedKey {
            place: place.to_string(),
            key: key.to_string(),
            why,
        });
    }
    if !report.unknown_selector_keys.iter().any(|k| k == key) {
        report.unknown_selector_keys.push(key.to_string());
    }
}

fn steps(list: &Value, report: &mut MigrateReport) {
    let Some(list) = list.as_sequence() else {
        return;
    };
    for item in list {
        // a bare `- verb` is a string and has no keys to read
        let Some(step) = item.as_mapping() else {
            continue;
        };
        for (verb, value) in step {
            if let Some(verb) = verb.as_str() {
                step_keys(verb, value, report);
            }
        }
    }
}

/// The row a verb is read by, under either of its spellings. `expect` is
/// the smix spelling of `assertVisible` and a verb with a row of its own;
/// `scroll` with an `element` is the smix spelling of `scrollUntilVisible`.
fn row_of(written: &str, value: &Value) -> Option<&'static smix_verbs::VerbKeys> {
    if written == "expect" {
        return smix_verbs::verb_keys(written);
    }
    if written == "scroll" && value.get("element").is_some() {
        return smix_verbs::verb_keys("scrollUntilVisible");
    }
    let entry = smix_verbs::find_by_maestro(written).or_else(|| smix_verbs::find_by_smix(written));
    match entry {
        Some(entry) => smix_verbs::verb_keys(entry.maestro_name),
        // the two script verbs have a row and no table entry
        None => smix_verbs::verb_keys(written),
    }
}

fn step_keys(written: &str, value: &Value, report: &mut MigrateReport) {
    // a verb with no row is reported by the verb pass
    let (Some(row), Some(map)) = (row_of(written, value), value.as_mapping()) else {
        return;
    };
    let selector = match row.keys {
        // every key is read as data
        Keys::Open(_) => return,
        Keys::None | Keys::Only(_) => false,
        Keys::Selector(_) => true,
    };
    let known = row.known();
    let refused = row.refusals();
    for (key, value) in map {
        let Some(key) = key.as_str() else { continue };
        if known.contains(&key) {
            under(key, value, report);
        } else {
            note(report, written, key, &refused);
        }
    }
    let has = |key: &str| map.get(key).is_some();
    if selector && has("label") && (has("id") || has("text")) {
        report.refused_keys.push(RefusedKey {
            place: written.to_string(),
            key: "label".to_string(),
            why: LABEL_NAMES_THE_ELEMENT,
        });
    }
}

/// Go on into what a key the parser reads holds: steps, selectors, or a
/// nested mapping with a row of its own.
fn under(key: &str, value: &Value, report: &mut MigrateReport) {
    let nested = smix_verbs::NESTED
        .iter()
        .find(|n| NESTED_HELD.contains(&n.name) && n.under.contains(&key));
    if STEP_LISTS.contains(&key) {
        steps(value, report);
    } else if let (Some(nested), Some(map)) = (nested, value.as_mapping()) {
        for (key, value) in map {
            let Some(key) = key.as_str() else { continue };
            if nested.keys.contains(&key) {
                under(key, value, report);
            } else {
                note(report, nested.name, key, nested.refused);
            }
        }
    } else if SELECTORS.contains(&key) {
        selector(value, false, report);
    } else if SELECTORS_OR_POINT.contains(&key) {
        selector(value, true, report);
    }
}

/// A selector nested inside a step. Only the keys refused by name are
/// reported from here: a nested mapping also carries keys of the verb it
/// sits in (`shown: { id, atLeast }`), which only the parser can tell from
/// a typo.
fn selector(value: &Value, point_stands_in: bool, report: &mut MigrateReport) {
    match value {
        Value::Sequence(list) => {
            for value in list {
                selector(value, point_stands_in, report);
            }
        }
        Value::Mapping(map) => {
            for (key, value) in map {
                let Some(key) = key.as_str() else { continue };
                if SELECTOR_KEYS.contains(&key) {
                    under(key, value, report);
                } else if SELECTOR_REFUSED.iter().any(|(k, _)| *k == key)
                    && !(point_stands_in && key == "point")
                {
                    note(report, "selector", key, SELECTOR_REFUSED);
                }
            }
        }
        _ => {}
    }
}

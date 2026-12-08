//! The key tables as lines of text, for a scan to compare with the
//! reference page.

use crate::keys::{HEADER_KEYS, HEADER_REFUSED, Refusal, SELECTOR_KEYS, SELECTOR_REFUSED};
use crate::{EXPECT_FORMS, NESTED, STEP_REFUSED, VERB_KEYS};

/// Every table of this crate, one group a line:
///
/// - `KEYS <group> | takes … | key … | refused …` — the names, for `HEADER`,
///   `SELECTOR`, `STEP`, one `VERB <name>` per verb, one `FORM expect.<key>`
///   per form of `expect`, and one `NESTED <name>` per nested mapping
/// - `SAYS <group>\t<key>\t<sentence>` — what a key refused by name is
///   refused with
pub fn describe_keys() -> Vec<String> {
    let mut out = Vec::new();
    let mut group = |name: String, parts: &[(&str, &[&str])], refused: &[Refusal]| {
        let names: Vec<&str> = refused.iter().map(|(k, _)| *k).collect();
        let mut line = format!("KEYS {name}");
        for (kind, names) in parts.iter().chain(&[("refused", names.as_slice())]) {
            if !names.is_empty() {
                line.push_str(&format!(" | {kind} {}", names.join(" ")));
            }
        }
        out.push(line);
        for (key, why) in refused {
            out.push(format!("SAYS {name}\t{key}\t{why}"));
        }
    };
    group("HEADER".into(), &[("key", HEADER_KEYS)], HEADER_REFUSED);
    group(
        "SELECTOR".into(),
        &[("key", SELECTOR_KEYS)],
        SELECTOR_REFUSED,
    );
    group("STEP".into(), &[], STEP_REFUSED);
    for row in VERB_KEYS {
        group(
            format!("VERB {}", row.verb),
            &[("takes", &row.forms()), ("key", row.own())],
            row.refused,
        );
    }
    for (lead, keys) in EXPECT_FORMS {
        group(format!("FORM expect.{lead}"), &[("key", keys)], &[]);
    }
    for nested in NESTED {
        let takes: &[&str] = if nested.selector {
            &["selector"]
        } else {
            &["mapping"]
        };
        group(
            format!("NESTED {}", nested.name),
            &[("takes", takes), ("key", nested.keys)],
            nested.refused,
        );
    }
    out
}

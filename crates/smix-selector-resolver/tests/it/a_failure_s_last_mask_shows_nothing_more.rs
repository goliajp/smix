//! What is masked last in a failure is taken from what the masks before it
//! left: it hides what they miss, and shows nothing they hid.

use smix_error::{Cause, FailureCode};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

const MASK: &str = "***";
const CUT: &str = "hunter2-marker";
const QUOTED: &str = r#"pa"ss-word1"#;
/// The words added to a step's failure after its masks.
const ADDED: &str = "step 2 (tapOn): ";

fn saying(said: &str) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!("message <{said}> end"),
        hint: Some(format!("hint <{said}> end")),
        suggestions: vec![format!("try <{said}> end"), format!("or <{said}> end")],
        device_log: vec![format!("log <{said}> end")],
        ..FailureInit::caused_by(Cause::App)
    })
}

/// Every sentence the last mask reads.
fn sentences(e: &ExpectationFailure) -> Vec<&str> {
    let mut all = vec![e.message.as_str(), e.hint.as_deref().expect("a hint")];
    all.extend(e.suggestions.iter().map(String::as_str));
    all.extend(e.device_log.iter().map(String::as_str));
    all
}

/// `e` after the masks made before the last one, in one of their orders,
/// `times` over as under an enclosing step.
fn masked(
    e: ExpectationFailure,
    secrets: &[&str],
    typed_first: bool,
    times: usize,
) -> ExpectationFailure {
    let secret = |e| (secrets.iter()).fold(e, |e: ExpectationFailure, s| e.without_secret(s));
    let mut e = e;
    for _ in 0..times {
        e = if typed_first {
            secret(e.without_typed(secrets[0]))
        } else {
            secret(e).without_typed(secrets[0])
        };
    }
    e.message = format!("{ADDED}{}", e.message);
    e
}

/// Whether `shown` is `before` with parts of it replaced by masks: what
/// stands between its masks stands in `before`, in order, from its first
/// character to its last.
fn shows_no_more(before: &str, shown: &str) -> bool {
    let parts: Vec<&str> = shown.split(MASK).collect();
    let [first, between @ .., last] = &parts[..] else {
        return before == shown;
    };
    let Some(rest) = before.strip_prefix(first) else {
        return false;
    };
    let Some(mut rest) = rest.strip_suffix(last) else {
        return false;
    };
    between.iter().all(|part| {
        let found = rest.find(part);
        rest = found.map_or("", |at| &rest[at + part.len()..]);
        found.is_some()
    })
}

#[test]
fn the_last_mask_shows_nothing_the_masks_before_it_hid() {
    let escaped = r#"pa\"ss-word1"#;
    // what is said, the secrets, and the match that is the last mask's
    let whole: &[&str] = &["tapOn", CUT];
    let cases: &[(&str, &[&str], &str)] = &[
        ("hunter2-ma…", &[CUT], "begun"),
        ("HUNTER2-Ma… hunter2-marker hun…", &[CUT, QUOTED], "begun"),
        (escaped, &[QUOTED], "escaped"),
        (
            r#"label=\"PA\"SS-word1\" "hunter2-marker""#,
            &[CUT, QUOTED],
            "escaped",
        ),
        (r#"x pa\"ss-word1 "word1" y"#, &[QUOTED, CUT], "escaped"),
        (r"held a\nbcd", &["a\nbcd"], "escaped"),
        ("nothing of it", whole, "whole"),
        ("hunter2-marker", whole, "whole"),
        ("hu… hunter2-marker \"nter2\"", &[CUT], "none"),
        (r#"pa\"ss-wo…"#, &[QUOTED], "none"),
        ("2 and 2", &["2"], "none"),
    ];
    let mut changed = std::collections::BTreeMap::new();
    let (mut walked, mut hidden) = (0, 0);
    for &(said, secrets, by) in cases {
        for typed_first in [true, false] {
            for times in [1, 2] {
                let before = masked(saying(said), secrets, typed_first, times);
                let after = before.clone().without_what_is_left(secrets);
                for (before, after) in sentences(&before).into_iter().zip(sentences(&after)) {
                    assert!(shows_no_more(before, after), "{before}\n{after}");
                    assert!(after.contains('<') && after.ends_with("> end"), "{after}");
                    *changed.entry(by).or_insert(0) += usize::from(before != after);
                    hidden += usize::from(before.contains(MASK));
                    walked += 1;
                }
            }
        }
    }
    assert_eq!(walked, 220);
    assert!(hidden > 0, "the masks before the last one hid nothing");
    // five sentences in each of four orders, and only the message for the
    // secret that stands in the words added to it
    let expected = [("begun", 40), ("escaped", 80), ("none", 0), ("whole", 8)];
    assert_eq!(changed, expected.into_iter().collect());
}

#[test]
fn the_comparison_finds_a_character_that_is_back() {
    assert!(shows_no_more("a *** b hun…", "a *** b ***…"));
    assert!(shows_no_more("a b", "a b"));
    for back in ["a h*** b ***…", "a ***r b ***…", "a *** b", "a  b hun…"] {
        assert!(!shows_no_more("a *** b hun…", back), "{back}");
    }
}

#[test]
fn every_sentence_loses_what_was_left_and_keeps_its_other_words() {
    let mut walked = 0;
    for (said, secret, left) in [
        ("bad gateway ==hunter2-ma…", CUT, "bad gateway ==***…"),
        (r#"{"label":"pa\"ss-word1"}"#, QUOTED, r#"{"label":"***"}"#),
    ] {
        let mut e = saying(said);
        e.visible_elements = serde_json::from_value(serde_json::json!([{
            "role": "textField", "name": said, "text": said, "id": said, "enabled": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0},
        }]))
        .expect("an element");
        let untouched = serde_json::to_value(&e.visible_elements).expect("json");
        let e = e.without_what_is_left(&[secret]);
        assert_eq!(
            sentences(&e),
            [
                format!("message <{left}> end"),
                format!("hint <{left}> end"),
                format!("try <{left}> end"),
                format!("or <{left}> end"),
                format!("log <{left}> end"),
            ]
        );
        // what names or lists an element is not a sentence
        let listed = serde_json::to_value(&e.visible_elements).expect("json");
        assert_eq!(listed, untouched);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

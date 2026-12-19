use serde_json::{Value, json};
use smix_runner_wire::typed::{FocusJudged, FocusNotJudged};

use super::*;

const NO_VALUE: &str = "the field has no value the runner can read";
const NO_FOCUS: &str = "no element held the keyboard focus when the runner looked after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NOT_SEEN: &str = "what the tap matched was not in the runner's view of the screen after the tap, so it was not checked that the focus was in { text=\"Email\" }";
const NAMELESS: &str = "{ text=\"Email\" } matched an element with no identifier, no label and no words of its own to find it by, so it was not checked that the keyboard focus was in it";
const ELSEWHERE: &str = "another element held the keyboard focus when the runner looked after the tap, so the focus was not seen in { text=\"Email\" }";
const NO_WORD: &str = "the runner did not say that the keyboard focus was in { text=\"Email\" }, so it was not checked";
const MAY: &str = "the keys may have been sent";
const BRING_UP: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";

fn body(reading: &str) -> Value {
    match reading {
        "unread" => json!({"ok": true, "readOutcome": "unread", "unreadBecause": "no_value"}),
        "matched" => {
            json!({"ok": true, "readOutcome": "matched", "beforeLength": 0, "heldLength": 6, "typedLength": 6})
        }
        "differs" => json!({"ok": false, "readOutcome": "differs", "error": "text_did_not_land",
            "beforeLength": 0, "heldLength": 1, "typedLength": 6, "heldText": "x"}),
        _ => unreachable!(),
    }
}

fn judged(answer: Value, tapped: TappedSaid) -> (TypedRead, Option<String>) {
    let selector: Selector = serde_json::from_value(json!({"text":"Email"})).unwrap();
    let result = read_of(
        "fill",
        "/fill",
        Some(&selector),
        serde_json::from_value(answer).unwrap(),
        &TypedAsk::default(),
        tapped,
    );
    match result {
        Ok(read) => (read, None),
        Err(e) => {
            assert_eq!(e.code, smix_error::FailureCode::AssertionFailed);
            (e.typed.expect("differs keeps its reading"), Some(e.message))
        }
    }
}

#[test]
fn every_focus_note_is_applied_once_to_the_reading_and_to_its_wire_result() {
    use TappedSaid::*;

    let rows = [
        (
            Sent,
            Some("noFocusSeen"),
            Some("noFocusSeen"),
            FocusNotJudged::NoFocusSeen,
            NO_FOCUS,
        ),
        (
            Sent,
            Some("tappedNotSeen"),
            Some("tappedNotSeen"),
            FocusNotJudged::TappedNotSeen,
            NOT_SEEN,
        ),
        (
            NothingToNameIt,
            Some("boxHoldsNoField"),
            Some("boxHoldsNoField"),
            FocusNotJudged::NothingToNameIt,
            NAMELESS,
        ),
        (
            NothingToNameIt,
            None,
            Some("tappedNotSent"),
            FocusNotJudged::NothingToNameIt,
            NAMELESS,
        ),
        (
            NotFoundAgain,
            Some("boxHoldsNoField"),
            Some("boxHoldsNoField"),
            FocusNotJudged::NoPositiveWord,
            NO_WORD,
        ),
        (
            NotFoundAgain,
            None,
            None,
            FocusNotJudged::NoPositiveWord,
            NO_WORD,
        ),
        (
            Sent,
            Some("boxHoldsNoField"),
            Some("boxHoldsNoField"),
            FocusNotJudged::NoPositiveWord,
            NO_WORD,
        ),
        (
            Sent,
            Some("elsewhere"),
            Some("elsewhere"),
            FocusNotJudged::Elsewhere,
            ELSEWHERE,
        ),
        (
            Sent,
            Some("sideways"),
            None,
            FocusNotJudged::NoPositiveWord,
            NO_WORD,
        ),
        (Sent, None, None, FocusNotJudged::NoPositiveWord, NO_WORD),
    ];
    let mut seen = 0;
    for (tapped, wire, word, reason, sentence) in rows {
        for outcome in ["unread", "matched", "differs"] {
            let mut body = body(outcome);
            let (baseline, original_failure) = judged(body.clone(), NotAsked);
            if let Some(wire) = wire {
                body["focusJudged"] = wire.into();
            }
            let (read, failure) = judged(body, tapped);
            assert_eq!(read.focus_not_judged(), Some(reason));
            let mut expected = serde_json::to_value(&baseline).unwrap();
            if let Some(word) = word {
                expected["focusJudged"] = word.into();
            }
            match outcome {
                "matched" | "differs" if tapped.target_sent() => {
                    let mut why = format!("{sentence}; {MAY}");
                    // an answer with no word is put down to an older runner
                    if wire.is_none() {
                        why.push_str(&format!("; {BRING_UP}"));
                    }
                    expected["readOutcome"] = "unread".into();
                    expected["unreadBecause"] = "focus_not_judged".into();
                    expected["after"] = Value::Null;
                    expected["why"] = why.clone().into();
                    expected["warning"] = why.into();
                    assert_eq!(failure, None);
                }
                "unread" => {
                    expected["why"] = format!("{sentence}; {NO_VALUE}").into();
                    assert_eq!(failure, None);
                }
                "matched" => {
                    expected["warning"] = sentence.into();
                    assert_eq!(failure, None);
                }
                "differs" => {
                    let original = original_failure.unwrap();
                    assert!(original.contains("\"x\""), "{original}");
                    assert_eq!(failure.unwrap(), format!("{original} [{sentence}]"));
                    assert_eq!(read.after().unwrap().text.as_deref(), Some("x"));
                }
                _ => unreachable!(),
            }
            assert_eq!(
                serde_json::to_value(&read).unwrap(),
                expected,
                "{tapped:?} {outcome}"
            );
            seen += 1;
        }
    }
    assert_eq!(seen, 30);
}

#[test]
fn a_judged_box_and_a_request_that_asked_nothing_have_no_focus_sentence() {
    let mut with_word = 0;
    for (tapped, wire, word) in [
        (TappedSaid::Sent, "in", Some("in")),
        (TappedSaid::Sent, "inBox", Some("inBox")),
        (TappedSaid::NothingToNameIt, "inBox", Some("inBox")),
        (TappedSaid::NotFoundAgain, "inBox", Some("inBox")),
        (TappedSaid::NotAsked, "noFocusSeen", None),
        (TappedSaid::NotAsked, "tappedNotSeen", None),
        (TappedSaid::NotAsked, "inBox", None),
        (TappedSaid::NotAsked, "in", None),
        (TappedSaid::NotAsked, "boxHoldsNoField", None),
    ] {
        let mut body = body("unread");
        let (baseline, _) = judged(body.clone(), TappedSaid::NotAsked);
        body["focusJudged"] = wire.into();
        let (read, failure) = judged(body, tapped);
        assert_eq!(failure, None);
        assert_eq!(read.focus_not_judged(), None);
        assert_eq!(read.warning(), None);
        assert_eq!(read.why(), Some(NO_VALUE));
        let mut expected = serde_json::to_value(&baseline).unwrap();
        if let Some(word) = word {
            expected["focusJudged"] = word.into();
            with_word += 1;
        }
        assert_eq!(serde_json::to_value(&read).unwrap(), expected);
    }
    assert_eq!(with_word, 4);
    assert_eq!(FocusJudged::of_wire("tappedNotSent"), None);
    assert_eq!(FocusJudged::of_wire("sideways"), None);
    for (judged, expected) in [
        (FocusJudged::In, true),
        (FocusJudged::InBox, true),
        (FocusJudged::NoFocusSeen, false),
        (FocusJudged::TappedNotSeen, false),
        (FocusJudged::BoxHoldsNoField, false),
        (FocusJudged::Elsewhere, false),
        (FocusJudged::TappedNotSent, false),
    ] {
        assert_eq!(judged.judged(), expected);
    }
}

#[test]
fn a_focus_in_another_element_reaches_the_bindings_in_its_wire_word() {
    let read = TypedRead::unread(NO_VALUE).with_focus_judged(FocusJudged::Elsewhere);
    let bound = crate::binding::BindingTypedRead::from(read);
    assert_eq!(bound.focus_judged.as_deref(), Some("elsewhere"));
}

#[test]
fn only_an_android_runner_that_went_on_unseen_is_called_older() {
    let selector: Selector = serde_json::from_value(json!({"text":"Email"})).unwrap();
    let rows = [
        ("/input-text", "tappedNotSeen", Some("node"), true),
        ("/input-text", "tappedNotSeen", None, true),
        // the same route of an iOS runner, which still goes on
        ("/input-text", "tappedNotSeen", Some("identifier"), false),
        ("/input-text", "tappedNotSeen", Some("typeAndFrame"), false),
        ("/fill", "tappedNotSeen", Some("identifier"), false),
        // this tree's Android runner still goes on and says so
        ("/input-text", "boxHoldsNoField", Some("node"), false),
        ("/input-text", "sideways", Some("node"), false),
    ];
    let mut hinted = 0;
    for (route, word, by, older) in rows {
        let mut body = body("matched");
        body["focusJudged"] = word.into();
        if let Some(by) = by {
            body["identifiedBy"] = by.into();
        }
        let answer = serde_json::from_value(body).unwrap();
        let ask = TypedAsk::default();
        let sent = TappedSaid::Sent;
        let read = read_of("fill", route, Some(&selector), answer, &ask, sent).unwrap();
        let why = read.why().unwrap();
        assert_eq!(
            why.contains(BRING_UP),
            older,
            "{route} {word} {by:?}: {why}"
        );
        hinted += usize::from(older);
    }
    assert_eq!(hinted, 2);
    for (word, older) in [("tappedNotSeen", true), ("boxHoldsNoField", false)] {
        let body = json!({"ok": true, "status": "ok", "held": 0, "deletes": 0, "clears": 1,
            "focusJudged": word});
        let answer = serde_json::from_value(body).unwrap();
        let ask = TypedAsk::default();
        let sent = TappedSaid::Sent;
        let cleared =
            cleared_of("clear", "/clear-text", Some(&selector), answer, &ask, sent).unwrap();
        assert_eq!(cleared.warning.unwrap().contains(BRING_UP), older, "{word}");
    }
}

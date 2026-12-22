use super::{differs, fill, focused, matched, said, unread, value, warnings};
use crate::a_scope_is_taken_in_turn::text;
use crate::an_act_is_read_back::{android_runner, android_screen, delivered_to, json, ok};
use crate::an_act_is_read_from_the_tree::{field, tap_lands_on_email};
use crate::plain_runner::{Asked, runner};
use crate::side_by_side::side_by_side;
use serde_json::Value;
use std::process::Output;

const NO_VALUE: &str = "the field has no value the runner can read";
const OLDER: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";

fn named(platform: &str, selector: &str, body: Value) -> Output {
    asked(platform, selector, body, &[]).0
}

fn asked(platform: &str, selector: &str, body: Value, flags: &[&str]) -> (Output, Asked) {
    let (port, sent) = if platform == "android" {
        let screen = android_screen(value!([{
            "rawType": "android.widget.EditText", "role": "textField", "identifier": "email",
            "enabled": true, "selected": false, "hasFocus": true, "visible": true,
            "bounds": { "x": 30, "y": 200, "w": 500, "h": 80 },
        }]));
        android_runner(&[
            ("/tree", screen),
            ("/tap-at-norm-coord", delivered_to("email", None)),
            (
                "/clear-text",
                json(
                    value!({"ok": true, "method": "select-delete", "heldLength": 0, "readOutcome": "matched", "focusJudged": "in"}),
                ),
            ),
            ("/input-text", json(body)),
        ])
    } else {
        let node = if selector == "role:textField" {
            field(value!({"label": "", "identifier": ""}))
        } else {
            field(value!({}))
        };
        runner(
            &[("/tree", node), tap_lands_on_email(), ("/fill", json(body))],
            ok(),
        )
    };
    let flags = [&["--text", "hello"], flags].concat();
    (fill(platform, selector, port, &flags, &[]), sent)
}

fn focus_word(out: &Output, result: &Value, word: Option<&str>) {
    let transcript = text(out);
    match word {
        Some(word) => assert_eq!(result["focusJudged"], word, "{transcript}"),
        None => assert!(result.get("focusJudged").is_none(), "{transcript}"),
    }
    assert_eq!(
        String::from_utf8_lossy(&out.stdout)
            .matches("\"focusJudged\"")
            .count(),
        usize::from(word.is_some())
    );
    assert_eq!(
        transcript.matches("focusNotJudged").count(),
        0,
        "{transcript}"
    );
}

#[test]
fn the_focus_note_accompanies_each_read_outcome_and_the_focus_word() {
    let rows = [
        (
            "text:Email",
            Some("noFocusSeen"),
            Some("noFocusSeen"),
            "no element held the keyboard focus when the runner looked after the tap",
        ),
        (
            "text:Email",
            Some("tappedNotSeen"),
            Some("tappedNotSeen"),
            "what the tap matched was not in the runner's view of the screen after the tap",
        ),
        // a field with no name is named by its place, and an answer with no
        // word for the focus does not say the focus was in it
        (
            "role:textField",
            None,
            None,
            "the runner did not say that the keyboard focus was in",
        ),
    ];
    side_by_side(&rows, |&(selector, runner_word, word, starts)| {
        let with_focus = |mut body: Value| {
            if let Some(w) = runner_word {
                body["focusJudged"] = w.into();
            }
            body
        };
        let out = named("ios", selector, with_focus(unread("no_value")));
        let result = said(&out, 0);
        focus_word(&out, &result, word);
        assert_eq!(result["verified"], false, "{result}");
        let why = result["why"].as_str().expect("the reading's reason");
        let (note, reading) = why.split_once("; ").expect("both reasons");
        assert_eq!(why.matches(starts).count(), 1, "{result}");
        assert_eq!(why.matches(NO_VALUE).count(), 1, "{result}");
        assert_eq!(reading, NO_VALUE);
        assert_eq!(warnings(&out), 0);

        // this smix's runner refuses at either word and always writes one,
        // so what reads otherwise is an older runner's
        for body in [matched(5), differs(5, "HELLO", false)] {
            let out = named("ios", selector, with_focus(body));
            let result = said(&out, 0);
            focus_word(&out, &result, word);
            let why = format!("{note}; the keys may have been sent; {OLDER}");
            assert_eq!(result["verified"], false, "{result}");
            assert_eq!(result["readOutcome"], "unread", "{result}");
            assert_eq!(result["why"], why, "{result}");
            assert_eq!(result["warning"], why, "{result}");
            assert_eq!(warnings(&out), 1, "{}", text(&out));
            assert_eq!(text(&out).matches("HELLO").count(), 0, "{result}");
        }
    });
}

#[test]
fn a_judged_or_unnamed_focus_adds_no_note() {
    for (platform, selector, word) in [
        ("ios", "text:Email", "in"),
        ("android", "id:email", "inBox"),
    ] {
        let mut body = unread("no_value");
        body["focusJudged"] = word.into();
        let out = named(platform, selector, body);
        let result = said(&out, 0);
        focus_word(&out, &result, Some(word));
        assert_eq!(result["why"], NO_VALUE, "{result}");
        // Android empties the field in a request of its own and says how
        let by = result.get("clearedBy").and_then(Value::as_str);
        assert_eq!(
            by,
            (platform == "android").then_some("select-delete"),
            "{result}"
        );
        assert!(result.get("warning").is_none(), "{result}");
        assert_eq!(warnings(&out), 0);
    }
    let (out, _) = focused("ios", matched(5), &["--text", "hello"], &[]);
    let result = said(&out, 0);
    assert_eq!(result["readOutcome"], "matched", "{result}");
    let transcript = text(&out);
    for key in ["focusJudged", "focusNotJudged"] {
        assert_eq!(transcript.matches(key).count(), 0, "{transcript}");
    }
}

#[test]
fn a_named_fill_that_sets_its_text_asks_for_a_clear_without_keys() {
    let mut body = matched(5);
    body["focusJudged"] = "in".into();
    for (flags, method, set_first) in [
        (&["--set-text"][..], "setText", Some(&Value::Bool(true))),
        (&[], "type", None),
    ] {
        body["method"] = method.into();
        let (out, sent) = asked("android", "id:email", body.clone(), flags);
        said(&out, 0);
        let sent = sent.lock().expect("calls");
        let clears: Vec<&Value> = sent
            .iter()
            .filter(|(path, _)| path == "/clear-text")
            .map(|(_, body)| body)
            .collect();
        assert_eq!(clears.len(), 1, "{sent:?}");
        assert_eq!(clears[0].get("setFirst"), set_first, "{flags:?}");
    }
}

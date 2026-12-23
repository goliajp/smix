//! `forceKeyEvents` is for the call that gives it, and a fill refused for
//! the keyboard focus says where the focus was.

use super::a_fill_that_reads_other_text_is_an_error::{
    answer, error, message, result, serving, tool,
};
use serde_json::{Value, json};

fn matched() -> Value {
    json!({"ok":true,"readOutcome":"matched","beforeLength":0,"heldLength":3,"typedLength":3,
        "masked":false,"identifiedBy":"identifier","focusJudged":"in"})
}

fn forced() -> Value {
    json!({"target":{"id":"phone"},"text":"abc","forceKeyEvents":true})
}

fn plain() -> Value {
    json!({"target":{"id":"phone"},"text":"abc"})
}

#[test]
fn a_call_without_the_option_sends_no_mode_after_one_that_gave_it() {
    let fails = json!({"ok":false,"error":"field_not_empty","beforeLength":3,"clears":2,
        "remainsLength":3,"remainsText":"old","masked":false});
    let mut walked = 0;
    for (first, first_fails) in [(matched(), false), (fails, true)] {
        let (mut server, asked, _machine) = serving(vec![answer(first), answer(matched())], true);
        let (reply, _) = tool(&mut server, 3, "smix_fill", forced());
        assert_eq!(reply.get("error").is_some(), first_fails, "{reply}");
        let (reply, _) = tool(&mut server, 4, "smix_fill", plain());
        assert_eq!(result(&reply)["verified"], true, "{reply}");

        let modes = asked.modes();
        let log = asked.lock().expect("the runner's log");
        let fills: Vec<_> = log
            .iter()
            .zip(&modes)
            .filter(|((path, _), _)| path == "/fill")
            .map(|((_, body), mode)| (mode.as_deref(), body.get("tapped").is_some()))
            .collect();
        // the request with the option names its target too: the runner then
        // goes on whatever it sees, and says so
        assert_eq!(fills, [(Some("key-events"), true), (None, true)]);
        assert_eq!(modes.iter().flatten().count(), 1, "{modes:?}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_forced_call_whose_focus_was_not_seen_in_the_field_is_unread_with_the_warning() {
    let mut walked = 0;
    for word in ["elsewhere", "tappedNotSeen", "noFocusSeen"] {
        for runner_s in [true, false] {
            let mut body = if runner_s {
                json!({"ok":true,"readOutcome":"unread","unreadBecause":"focus_not_judged",
                    "saw":"typed","typedLength":3})
            } else {
                matched()
            };
            body["focusJudged"] = json!(word);
            let (mut server, _, _machine) = serving(vec![answer(body)], true);
            let (reply, _) = tool(&mut server, 3, "smix_fill", forced());
            let fields = result(&reply);
            assert_eq!(fields["verified"], false, "{reply}");
            assert_eq!(fields["readOutcome"], "unread", "{reply}");
            assert_eq!(fields["focusJudged"], word, "{reply}");
            let warning = fields["warning"].as_str().expect("a warning");
            assert!(
                warning.ends_with("old text may remain in the field"),
                "{reply}"
            );
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[test]
fn a_refusal_for_the_focus_says_where_it_was_and_names_the_option_of_this_tool() {
    let elsewhere = json!({"ok":false,"error":"focus_not_in_target","tappedTakesText":true,
        "waitedMs":6000,
        "focused":{"identifier":"other","type":"textField","frame":[0.0,0.0,1.0,1.0]}});
    let gone = json!({"ok":false,"error":"focus_not_in_target","tappedSeen":false,
        "waitedMs":6000});
    let not_seen = json!({"ok":false,"error":"focus_not_seen","waitedMs":6000,
        "saw":"no element held the keyboard focus for 6 s"});
    let mut walked = 0;
    for (refusal, focus, names_the_option) in [
        (
            elsewhere,
            json!({"tappedSeen":true,"waitedMs":6000,
                "focused":{"identifier":"other","type":"textField","frame":[0.0,0.0,1.0,1.0]}}),
            true,
        ),
        (gone, json!({"tappedSeen":false,"waitedMs":6000}), false),
        (not_seen, json!({"tappedSeen":true,"waitedMs":6000}), true),
    ] {
        let (mut server, _, _machine) = serving(vec![answer(refusal)], true);
        let (reply, wire) = tool(&mut server, 3, "smix_fill", plain());
        let error = error(&reply);
        let data = &error["data"];
        assert_eq!(data["focus"], focus, "{reply}");
        assert_eq!(data["ok"], false, "{reply}");
        assert_eq!(data["verb"], "smix_fill", "{reply}");
        assert_eq!(data["code"], "ELEMENT_NOT_FOUND", "{reply}");
        for of_a_reading in ["focusJudged", "readOutcome", "before", "after"] {
            assert!(data.get(of_a_reading).is_none(), "{of_a_reading}: {reply}");
        }
        assert_eq!(wire.matches("--force-key-events").count(), 0, "{wire}");
        let named = message(error).matches("set forceKeyEvents: ").count();
        assert_eq!(named, usize::from(names_the_option), "{reply}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

/// What is masked in the hint is this tool's own sentence, so a text that
/// stands in it cannot bring back the words of another surface.
#[test]
fn the_option_is_named_whatever_was_typed() {
    let mut walked = 0;
    for (typed, plainly, as_a_secret) in [
        ("hello", "set forceKeyEvents: ", "set forceKeyEvents: "),
        ("pass", "set forceKeyEvents: ", "set forceKeyEvents: "),
        ("force", "set ***KeyEvents: ", "set ***KeyEvents: "),
        // only a declared secret is masked in any case
        ("events", "set forceKeyEvents: ", "set forceKey***: "),
    ] {
        for (secret, named) in [(false, plainly), (true, as_a_secret)] {
            let refusal = json!({"ok":false,"error":"focus_not_seen","waitedMs":6000});
            let (mut server, _, _machine) = serving(vec![answer(refusal)], true);
            let arguments = json!({"target":{"id":"phone"},"text":typed,"secret":secret});
            let (reply, wire) = tool(&mut server, 3, "smix_fill", arguments);
            let said = message(error(&reply));
            assert_eq!(said.matches(named).count(), 1, "{typed} {secret}: {said}");
            assert!(said.contains("old text may remain"), "{said}");
            for of_another_surface in ["key-", "with_force", "with_***", "(true)"] {
                assert_eq!(wire.matches(of_another_surface).count(), 0, "{wire}");
            }
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
}

/// A field whose identifier mirrors what it holds names the secret.
#[test]
fn a_secret_in_the_name_of_what_held_the_focus_is_not_said() {
    const SECRET: &str = "hunter2-marker";
    let mut walked = 0;
    for said in [SECRET, "HUNTER2-Marker", "nter2-mark"] {
        let focused = json!({"identifier":said,"type":"searchField","frame":[0.0,0.0,1.0,1.0]});
        let refusal = json!({"ok":false,"error":"focus_not_in_target","tappedTakesText":true,
            "waitedMs":6000,"focused":focused});
        let unread = json!({"ok":true,"readOutcome":"unread","unreadBecause":"focus_not_judged",
            "focusJudged":"elsewhere","typedLength":14,"focused":focused});
        for (body, forced) in [(refusal, false), (unread, true)] {
            let (mut server, _, _machine) = serving(vec![answer(body)], true);
            let arguments = json!({"target":{"id":"phone"},"text":SECRET,"secret":true,
                "forceKeyEvents":forced});
            let (reply, wire) = tool(&mut server, 3, "smix_fill", arguments);
            let wire = wire.to_lowercase();
            assert!(!wire.contains(&said.to_lowercase()), "{said}: {wire}");
            let kind = if forced {
                &result(&reply)["warning"]
            } else {
                &error(&reply)["data"]["focus"]["focused"]["type"]
            };
            let kind = kind.as_str().expect("the kind is said");
            assert!(kind.contains("searchField"), "{reply}");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[test]
fn a_secret_in_the_name_of_the_filled_field_is_not_said_by_the_answer() {
    let (mut server, _, _machine) = serving(vec![answer(matched())], true);
    let arguments = json!({"target":{"id":"phone"},"text":"phone","secret":true});
    let (reply, wire) = tool(&mut server, 3, "smix_fill", arguments);
    assert_eq!(result(&reply)["verified"], true, "{reply}");
    assert!(!wire.contains("phone"), "{wire}");
    assert!(wire.contains("***"), "{wire}");
}

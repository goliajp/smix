//! `forceKeyEvents: true` on a typing step of a flow puts that step's own
//! request in key-events mode and no other's, and a step refused for want of
//! the focus names the key.

use super::a_chain_hit_is_said_the_same_everywhere::landed;
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::an_act_is_read_back::json;
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json as value};
use std::process::Output;

const DEVICE: &str = "5A1B0000-0000-4000-8000-0000000000F1";

fn matched() -> Answer {
    json(
        value!({ "ok": true, "readOutcome": "matched", "beforeLength": 0, "heldLength": 2,
        "typedLength": 2, "masked": false, "identifiedBy": "identifier", "focusJudged": "in" }),
    )
}

/// `smix run` of `body` and `extra` on an iOS runner whose `/fill` answers
/// `fill`, and what that runner was asked.
fn run(body: &str, fill: Answer, extra: &[&str]) -> (Output, Asked) {
    let host = Host::new("step-key-events");
    let devices = value!({ "devices": { "com.apple.CoreSimulator.SimRuntime.iOS-26-5": [{
        "udid": DEVICE, "name": "one", "state": "Booted", "isAvailable": true }] } });
    host.xcrun(&format!(
        "'simctl list devices'*) echo '{devices}';;\n*pbcopy*) cat > /dev/null;;"
    ));
    let claimed = host.run(&["lease", "claim", "--device", DEVICE, "--reason", "a test"]);
    assert!(claimed.status.success(), "{}", text(&claimed));
    let health = value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = value!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", json(health)),
        ("/session/open", json(session)),
        ("/tree", field(value!({ "identifier": "note" }))),
        ("/tap-at-norm-coord", landed("note")),
        ("/fill", fill),
    ];
    let (port, asked) = runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let (port, path) = (port.to_string(), host.at("flow.yaml"));
    std::fs::write(&path, format!("appId: jp.example.app\n---\n{body}")).expect("write the flow");
    let line = [
        &["run", "--platform", "ios", "--device", DEVICE][..],
        &["--runner-port", &port, "--env", "PW=hi"],
        extra,
        &[&path],
    ]
    .concat();
    (host.run(&line), asked)
}

/// Each `/fill` the runner got: its mode, and whether it named no field.
fn fills(asked: &Asked) -> Vec<(Option<String>, bool)> {
    let modes = asked.modes();
    let log = asked.lock().expect("the runner's log");
    let fills = log
        .iter()
        .zip(modes)
        .filter(|((path, _), _)| path == "/fill");
    fills
        .map(|((_, body), mode)| (mode, body.get("tapped").is_none_or(Value::is_null)))
        .collect()
}

const FORCED: Option<&str> = Some("key-events");

#[test]
fn a_step_s_key_events_mode_is_its_own_request_s() {
    let plain = "- inputText: { id: note, text: hi }\n";
    let rows = [
        (
            "- inputText: { id: note, text: hi, forceKeyEvents: true }\n",
            false,
        ),
        ("- inputText: { text: hi, forceKeyEvents: true }\n", true),
        (
            "- inputText: { id: note, secret: PW, forceKeyEvents: true }\n",
            false,
        ),
        ("- pasteText: { text: hi, forceKeyEvents: true }\n", true),
    ];
    let mut wrong = Vec::new();
    for (forced, no_target) in &rows {
        let body = format!("{forced}{plain}");
        let (out, asked) = run(&body, matched(), &[]);
        assert_eq!(out.status.code(), Some(0), "{forced}{}", text(&out));
        let want = [(FORCED.map(str::to_string), *no_target), (None, false)];
        let sent = fills(&asked);
        if sent != want || asked.modes().iter().flatten().count() != 1 {
            wrong.push(format!("{forced}{sent:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} sent otherwise:\n{}",
        wrong.len(),
        rows.len(),
        wrong.join("\n")
    );
    assert_eq!(rows.len(), 4);
}

#[test]
fn the_run_s_flag_still_puts_every_step_in_the_mode() {
    let body = "- inputText: { id: note, text: hi, forceKeyEvents: false }\n- inputText: hi\n";
    let (out, asked) = run(body, matched(), &["--force-key-events"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let sent = fills(&asked);
    let sent: Vec<_> = sent.iter().map(|(m, _)| m.as_deref()).collect();
    assert_eq!(sent, [FORCED, FORCED]);
}

#[test]
fn setting_the_text_and_forcing_its_keys_is_a_flow_that_does_not_run() {
    let body = "- inputText: { id: note, text: hi, method: setText, forceKeyEvents: true }\n";
    let (out, asked) = run(body, matched(), &[]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out));
    let said = text(&out);
    assert!(said.contains("`forceKeyEvents`"), "{said}");
    assert!(said.contains("`method: setText`"), "{said}");
    assert_eq!(fills(&asked).len(), 0);
}

#[test]
fn a_step_refused_for_want_of_the_focus_names_its_own_key() {
    let elsewhere = json(value!({ "ok": false, "error": "focus_not_in_target",
        "tappedTakesText": true, "waitedMs": 6000,
        "focused": { "identifier": "other", "type": "textField", "frame": [0.0, 0.0, 1.0, 1.0] } }));
    let nothing = Answer::new("404 Not Found", r#"{"error":"not_found","saw":"no focus"}"#);
    let mut walked = 0;
    for (body, fill) in [
        ("- inputText: { id: note, text: hi }\n", elsewhere),
        ("- inputText: hi\n", nothing.clone()),
        ("- pasteText: hi\n", nothing),
    ] {
        let (out, _) = run(body, fill, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(3), "{body}{said}");
        let named = "give this step `forceKeyEvents: true`, or run with --force-key-events: ";
        assert_eq!(said.matches(named).count(), 1, "{body}{said}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

#[test]
fn a_step_typed_unjudged_is_not_put_down_to_the_flag_alone() {
    let unjudged = json(value!({ "ok": true, "readOutcome": "unread",
        "unreadBecause": "focus_not_judged", "focusJudged": "noFocusSeen", "typedLength": 2 }));
    let body = "- inputText: { id: note, text: hi, forceKeyEvents: true }\n";
    let (out, _) = run(body, unjudged, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = text(&out);
    assert!(
        said.contains("typed with --force-key-events or `forceKeyEvents`: the keyboard focus"),
        "{said}"
    );
}

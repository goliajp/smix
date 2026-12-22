//! A fill aimed at a place replaces what the field holds, as one that names
//! its field does, and its clear is judged by the same place as its text:
//! iOS sends one `/fill` that clears with the place as `tapped`, Android a
//! `/clear-text` then an `/input-text`, both naming the place. A fill into
//! the focused field still clears nothing.

use crate::plain_runner::{Answer, Asked, runner};
use crate::tap_then_capture::node;
use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, Entry, PlaceTap, Platform, SimctlDriver};
use smix_error::FailureCode;
use smix_screen::Rect;
use smix_sdk::{App, ExpectationFailure, HttpRunnerClient, TypedAsk, TypedRead};
use std::time::Duration;

const AT: (f64, f64) = (0.25, 0.5);
const TYPED: &str = "abc";

fn ok(body: &Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

fn typed() -> Value {
    json!({"ok": true, "method": "setText", "readOutcome": "matched", "beforeLength": 0,
        "heldLength": 3, "typedLength": 3, "focusJudged": "inBox"})
}

fn emptied() -> Value {
    json!({"ok": true, "status": "ok", "method": "key-events", "clears": 1, "held": 0,
        "beforeLength": 5, "focusJudged": "inBox"})
}

fn elsewhere() -> Value {
    json!({"ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": {"identifier": "other", "type": "textField", "frame": [0, 20, 390, 50]}})
}

/// An app on `platform` whose runner answers each of `answers`.
fn app_on(platform: Platform, answers: &[(&'static str, Value)]) -> (App, Asked) {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 390.0,
        h: 844.0,
    };
    let screen = serde_json::to_value(node("application", None, rect, vec![])).expect("json");
    let display = json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0});
    let tapped = json!({"ok": true, "chain": []});
    let mut paths = vec![
        ("/tree", ok(&screen)),
        ("/tap-at-norm-coord", ok(&tapped)),
        ("/display", ok(&display)),
    ];
    paths.extend(answers.iter().map(|(path, body)| (*path, ok(body))));
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = match platform {
        Platform::Ios => Box::new(SimctlDriver::new(client)),
        Platform::Android => Box::new(AndroidDriver::new(client)),
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(driver, Box::new(device)).with_udid("UDID-TEST");
    (app, asked)
}

/// The typing requests the runner was sent, in order, with their bodies.
fn typing(asked: &Asked) -> Vec<(String, Value)> {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(path, _)| {
            matches!(
                path.as_str(),
                "/fill" | "/clear" | "/clear-text" | "/input-text"
            )
        })
        .cloned()
        .collect()
}

async fn at_the_place(app: &App, entry: Entry) -> Result<TypedRead, ExpectationFailure> {
    let ask = TypedAsk::default();
    match entry {
        Entry::Type => app.fill_at(AT, TYPED, &ask, PlaceTap::Make).await,
        Entry::Set => app.set_text_at(AT, TYPED, &ask, PlaceTap::Make).await,
    }
}

#[tokio::test]
async fn ios_fills_a_place_by_one_request_that_clears_and_names_the_place() {
    let (app, asked) = app_on(Platform::Ios, &[("/fill", typed())]);
    at_the_place(&app, Entry::Type).await.expect("typed");
    let sent = typing(&asked);
    let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/fill"], "{sent:?}");
    let body = &sent[0].1;
    assert_eq!(body["clearFirst"], json!(true), "{body}");
    assert_eq!(body["tapped"], json!({"point": [AT.0, AT.1]}), "{body}");
    assert_eq!(body["text"], TYPED, "{body}");
}

#[tokio::test]
async fn android_clears_a_place_then_types_both_naming_the_place() {
    let place = json!([AT.0, AT.1, 0.0, 0.0]);
    let mut walked = 0;
    for (entry, method) in [(Entry::Type, "type"), (Entry::Set, "setText")] {
        let answers = [("/clear-text", emptied()), ("/input-text", typed())];
        let (app, asked) = app_on(Platform::Android, &answers);
        at_the_place(&app, entry).await.expect("typed");
        let sent = typing(&asked);
        let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["/clear-text", "/input-text"], "{entry:?}: {sent:?}");
        assert_eq!(sent[0].1["focusRect"], place, "{entry:?}: {}", sent[0].1);
        assert_eq!(sent[1].1["focusRect"], place, "{entry:?}: {}", sent[1].1);
        assert_eq!(sent[1].1["method"], method, "{entry:?}: {}", sent[1].1);
        // a text set without the keyboard is cleared without its keys
        let set_first = matches!(entry, Entry::Set).then_some(&Value::Bool(true));
        assert_eq!(sent[0].1.get("setFirst"), set_first, "{entry:?}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn an_android_clear_refused_at_the_place_sends_no_text() {
    let mut walked = 0;
    for entry in [Entry::Type, Entry::Set] {
        let answers = [("/clear-text", elsewhere()), ("/input-text", typed())];
        let (app, asked) = app_on(Platform::Android, &answers);
        let e = at_the_place(&app, entry)
            .await
            .expect_err("the focus was in another field");
        assert_eq!(e.code, FailureCode::ElementNotFound, "{entry:?}: {e}");
        let sent = typing(&asked);
        let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["/clear-text"], "{entry:?}: {sent:?}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_fill_into_the_focused_field_clears_nothing() {
    let look = Duration::ZERO;
    let (app, asked) = app_on(Platform::Ios, &[("/fill", typed())]);
    app.fill(&smix_sdk::focused(), TYPED, look)
        .await
        .expect("typed");
    let sent = typing(&asked);
    let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/fill"], "{sent:?}");
    assert_eq!(sent[0].1["clearFirst"], json!(false), "{}", sent[0].1);

    let answers = [("/clear-text", emptied()), ("/input-text", typed())];
    let (app, asked) = app_on(Platform::Android, &answers);
    app.fill(&smix_sdk::focused(), TYPED, look)
        .await
        .expect("typed");
    let sent = typing(&asked);
    let paths: Vec<&str> = sent.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["/input-text"], "{sent:?}");
}

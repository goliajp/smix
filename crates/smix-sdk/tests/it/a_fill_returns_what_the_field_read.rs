//! `App::fill` returns what the field read back. A field that reads other
//! text fails and the keys are recorded as sent, and so are the deletes
//! of a clear that left the field full.

use crate::plain_runner::{Answer, Asked};
use crate::tap_then_capture::node;
use smix_driver::AndroidDriver;
use smix_screen::Rect;
use smix_sdk::{App, HttpRunnerClient, IssuedKind, SimctlClient, SimctlDriver, TypedAsk};
use smix_selector::{Modifiers, Selector};
use std::time::Duration;

pub(crate) fn email() -> Selector {
    Selector::Id {
        id: "email".into(),
        modifiers: Modifiers::default(),
    }
}

fn json(v: &impl serde::Serialize) -> Answer {
    Answer::new("200 OK", serde_json::to_string(v).expect("json"))
}

/// What a runner answers on the way into the field "email": the screen
/// that holds it, and the tap on it.
pub(crate) fn email_on_screen() -> [(&'static str, Answer); 2] {
    let rect = |x, y, w, h| Rect { x, y, w, h };
    let field = node(
        "textField",
        Some("email"),
        rect(10.0, 200.0, 300.0, 44.0),
        vec![],
    );
    let screen = node(
        "application",
        None,
        rect(0.0, 0.0, 390.0, 844.0),
        vec![field],
    );
    let tapped = serde_json::json!({"ok": true, "chain": [{
        "identifier": "email", "label": "", "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
    }]});
    [
        ("/tree", json(&screen)),
        ("/tap-at-norm-coord", json(&tapped)),
    ]
}

/// An app whose screen holds the field "email" and whose `/fill` answers `fill`.
fn app_answering(fill: serde_json::Value) -> (Asked, App) {
    let [tree, tap] = email_on_screen();
    let paths = [tree, tap, ("/fill", json(&fill))];
    let (port, asked) = crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

fn fills_in_ledger(app: &App) -> usize {
    let issued = app.issued_actions();
    issued.iter().filter(|a| a.kind == IssuedKind::Fill).count()
}

fn fill_bodies(asked: &Asked) -> Vec<serde_json::Value> {
    let log = asked.lock().expect("log");
    log.iter()
        .filter(|(p, _)| p == "/fill")
        .map(|(_, b)| b.clone())
        .collect()
}

const LOOK: Duration = Duration::from_secs(1);

#[tokio::test]
async fn a_fill_returns_the_reading_and_records_only_keys_that_went_out() {
    let (_, app) = app_answering(serde_json::json!({"ok": true, "readOutcome": "matched",
        "masked": false, "typedLength": 3, "beforeLength": 0, "heldLength": 3, "focusJudged": "in"}));
    let read = app.fill(&email(), "abc", LOOK).await.expect("matched");
    assert!(matches!(
        read.read_outcome(),
        smix_sdk::ReadOutcome::Matched
    ));

    let (asked, app) = app_answering(serde_json::json!({"ok": true, "readOutcome": "matched",
        "masked": false, "typedLength": 3, "beforeLength": 0, "heldLength": 3, "focusJudged": "in"}));
    let ask = TypedAsk {
        reads: Some("ABC".into()),
        secret: true,
        ..TypedAsk::default()
    };
    app.fill_with(&email(), "abc", &ask, LOOK)
        .await
        .expect("matched");
    let sent = fill_bodies(&asked);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        (&sent[0]["reads"], &sent[0]["secret"]),
        (&"ABC".into(), &true.into())
    );

    let (_, app) = app_answering(
        serde_json::json!({"ok": false, "error": "text_did_not_land",
        "readOutcome": "differs", "masked": false, "typedLength": 3, "beforeLength": 0,
        "heldLength": 3, "heldText": "abd", "focusJudged": "in"}),
    );
    app.fill(&email(), "abc", LOOK).await.expect_err("differs");
    assert_eq!(fills_in_ledger(&app), 1, "{:?}", app.issued_actions());

    let (_, app) = app_answering(serde_json::json!({"ok": false, "error": "field_not_empty",
        "masked": false, "beforeLength": 3, "remainsLength": 1, "remainsText": "x", "clears": 2, "focusJudged": "in"}));
    app.fill(&email(), "abc", LOOK)
        .await
        .expect_err("left full");
    assert_eq!(fills_in_ledger(&app), 1, "{:?}", app.issued_actions());
}

#[tokio::test]
async fn a_focus_refused_fill_leaves_no_record_on_either_platform() {
    let refusal = serde_json::json!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": true,
        "focused": {"identifier": "other-field", "type": "textField", "frame": [10, 20, 100, 50]},
        "waitedMs": 6000
    });
    let matched = serde_json::json!({
        "ok": true, "readOutcome": "matched", "focusJudged": "in",
        "typedLength": 3, "beforeLength": 0, "heldLength": 3
    });
    for refused in [true, false] {
        let ios_answer = if refused {
            refusal.clone()
        } else {
            matched.clone()
        };
        let (asked, ios) = app_answering(ios_answer);
        let result = ios.fill(&email(), "abc", LOOK).await;
        assert_record(&ios, result, refused);
        let bodies = fill_bodies(&asked);
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0]["tapped"]["identifier"], "email");
        // beside the name, the place of the tap
        assert!(bodies[0]["tapped"]["point"].is_array(), "{}", bodies[0]);

        let android_clear = if refused {
            refusal.clone()
        } else {
            serde_json::json!({
                "ok": true, "status": "ok", "held": 0, "beforeLength": 0, "focusJudged": "in"
            })
        };
        let [tree, tap] = email_on_screen();
        let (port, asked) = crate::plain_runner::runner(
            &[
                tree,
                tap,
                (
                    "/display",
                    json(&serde_json::json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0})),
                ),
                ("/clear-text", json(&android_clear)),
                ("/input-text", json(&matched)),
            ],
            Answer::new("404 Not Found", ""),
        );
        let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        let (device, _) = crate::switch_injection::RecordingDevice::new();
        let android = App::new_with(Box::new(AndroidDriver::new(client)), Box::new(device))
            .with_udid("UDID-TEST");
        let result = android.fill(&email(), "abc", LOOK).await;
        assert_record(&android, result, refused);
        let requests = asked.lock().expect("log");
        let clears: Vec<_> = requests
            .iter()
            .filter(|(p, _)| p == "/clear-text")
            .collect();
        assert_eq!(clears.len(), 1, "{requests:?}");
        // beside the name, the place of the tap
        let (_, tap) = requests
            .iter()
            .find(|(p, _)| p == "/tap-at-norm-coord")
            .expect("a tap");
        assert_eq!(
            clears[0].1["tapped"],
            serde_json::json!({"identifier": "email", "point": [tap["nx"], tap["ny"]]})
        );
        assert_eq!(
            requests.iter().filter(|(p, _)| p == "/input-text").count(),
            usize::from(!refused)
        );
    }
}

fn assert_record(
    app: &App,
    result: Result<smix_sdk::TypedRead, smix_selector_resolver::failure::ExpectationFailure>,
    refused: bool,
) {
    if refused {
        let error = result.expect_err("focus was outside the tap");
        assert_eq!(error.code, smix_error::FailureCode::ElementNotFound);
        assert!(error.typed.is_none());
    } else {
        assert_eq!(
            result.unwrap().read_outcome(),
            smix_sdk::ReadOutcome::Matched
        );
    }
    assert_eq!(
        fills_in_ledger(app),
        usize::from(!refused),
        "{:?}",
        app.issued_actions()
    );
}

/// Each way text goes into the focused field of an Android app whose
/// runner answers `/input-text` with a 500 of `error` saying `message`,
/// and what each failure says in full.
async fn said_by_each_entry(error: &str, message: &str, ask: &TypedAsk) -> Vec<String> {
    let body = serde_json::json!({"error": error, "message": message}).to_string();
    let (port, _) = crate::plain_runner::runner(
        &[(
            "/input-text",
            Answer::new("500 Internal Server Error", body),
        )],
        Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(Box::new(AndroidDriver::new(client)), Box::new(device))
        .with_udid("UDID-TEST");
    let focused = smix_sdk::focused();
    [
        app.fill_with(&focused, "hunter2", ask, LOOK).await,
        app.set_text_with(&focused, "hunter2", ask, LOOK).await,
        app.paste_text(Some("hunter2"), ask).await,
    ]
    .into_iter()
    .map(|got| {
        let e = got.expect_err("the runner answered 500");
        assert!(e.typed.is_none(), "{}", e.message);
        serde_json::to_string(&e).expect("json")
    })
    .collect()
}

#[tokio::test]
async fn a_secret_fill_that_fails_without_a_reading_says_nothing_a_runner_quoted() {
    let secret = TypedAsk {
        reads: Some("Hunter-2".into()),
        secret: true,
        ..TypedAsk::default()
    };
    // a runner older than `secret` quotes the text and what the field held
    let stopped = r#"input-text: pin lost focus, typing "hunter2"; it held "hunt" when last read"#;
    let all = said_by_each_entry("focus_left", stopped, &secret).await;
    assert_eq!(all.len(), 3);
    for said in &all {
        assert!(!said.to_lowercase().contains("hunt"), "{said}");
        assert!(said.contains("focus_left"), "{said}");
    }
    // the pair: text that is no secret is told as the runner told it
    let all = said_by_each_entry("focus_left", stopped, &TypedAsk::default()).await;
    assert_eq!(all.iter().filter(|s| s.contains("hunt")).count(), 3);

    // a refusal before any key keeps the runner's sentence, with the text
    // and what the field was to read masked in it
    let nothing_focused = r#"no field had focus for "hunter2", to read "Hunter-2", under a dialog"#;
    let all = said_by_each_entry("no_focused_field", nothing_focused, &secret).await;
    assert_eq!(all.len(), 3);
    for said in &all {
        assert!(!said.to_lowercase().contains("hunter"), "{said}");
        assert!(said.contains("under a dialog"), "{said}");
    }
}

/// The pair of the older body above: this runner's own 500 for a field
/// lost part-way carries a reading, and so does the failure.
#[tokio::test]
async fn typing_stopped_by_a_lost_focus_carries_its_reading_and_no_part_of_a_secret() {
    let saw = r#"it held "hunt" after 1 of 2 chunks"#;
    let body = serde_json::json!({"error": "focus_left", "readOutcome": "unread",
        "unreadBecause": "focus_left", "chunksSent": 1, "beforeLength": 0, "saw": saw})
    .to_string();
    for secret in [false, true] {
        let failed = Answer::new("500 Internal Server Error", body.clone());
        let (port, _) = crate::plain_runner::runner(
            &[("/input-text", failed)],
            Answer::new("404 Not Found", ""),
        );
        let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        let (device, _) = crate::switch_injection::RecordingDevice::new();
        let app = App::new_with(Box::new(AndroidDriver::new(client)), Box::new(device))
            .with_udid("UDID-TEST");
        let ask = TypedAsk {
            secret,
            ..TypedAsk::default()
        };
        let e = app
            .set_text_with(&smix_sdk::focused(), "hunter2", &ask, LOOK)
            .await
            .expect_err("typing stopped");
        let said = serde_json::to_string(&e).expect("json");
        assert_eq!(said.contains("hunt"), !secret, "{said}");
        let typed = e.typed.expect("the reading");
        assert_eq!(typed.unread_because(), Some("focus_left"));
    }
}

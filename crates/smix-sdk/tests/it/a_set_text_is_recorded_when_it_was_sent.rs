//! A text set without the keyboard is in the ledger when it can have
//! reached a field. iOS refuses it before anything is sent, and a ledger
//! that held it would explain a change by an action that never was.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::{Answer, runner};
use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, PlaceTap, Platform, SimctlDriver};
use smix_error::{Cause, FailureCode};
use smix_sdk::{App, ExpectationFailure, HttpRunnerClient, IssuedKind, TypedAsk, TypedRead};
use std::time::Duration;

const AT: (f64, f64) = (0.25, 0.5);
const SECRET: &str = "hunter2";

#[derive(Clone, Copy, Debug)]
enum Into {
    Named,
    Place,
}

struct Entered {
    out: Result<TypedRead, ExpectationFailure>,
    sent: usize,
    fills: Vec<Option<String>>,
}

/// What setting [`SECRET`] gave when the runner answers with `answers`.
async fn set(
    platform: Platform,
    into: Into,
    answers: &[(&str, Answer)],
    ask: &TypedAsk,
) -> Entered {
    let [tree, tap] = email_on_screen();
    let display = json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0});
    let mut paths = vec![
        tree,
        tap,
        ("/display", Answer::new("200 OK", display.to_string())),
    ];
    paths.extend_from_slice(answers);
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = match platform {
        Platform::Ios => Box::new(SimctlDriver::new(client)),
        Platform::Android => Box::new(AndroidDriver::new(client)),
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(driver, Box::new(device)).with_udid("UDID-TEST");
    let out = match into {
        Into::Named => {
            app.set_text_with(&email(), SECRET, ask, Duration::from_secs(1))
                .await
        }
        Into::Place => app.set_text_at(AT, SECRET, ask, PlaceTap::Make).await,
    };
    let log = asked.lock().expect("log");
    let sent = log.iter().filter(|(p, _)| p == "/input-text").count();
    let fills = app.issued_actions().into_iter();
    let fills = fills.filter(|a| a.kind == IssuedKind::Fill);
    Entered {
        out,
        sent,
        fills: fills.map(|a| a.target_hint).collect(),
    }
}

fn ok(body: Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

fn elsewhere(identifier: &str) -> Answer {
    ok(
        json!({"ok": false, "error": "focus_not_in_target", "tappedTakesText": true,
        "waitedMs": 6000,
        "focused": {"identifier": identifier, "type": "textField", "frame": [0, 20, 390, 50]}}),
    )
}

fn emptied() -> (&'static str, Answer) {
    let body = json!({"ok": true, "status": "ok", "method": "already-empty", "clears": 0,
        "held": 0, "beforeLength": 0, "focusJudged": "in"});
    ("/clear-text", ok(body))
}

#[tokio::test]
async fn ios_refuses_it_and_leaves_no_record() {
    let mut walked = 0;
    for into in [Into::Named, Into::Place] {
        let done = set(Platform::Ios, into, &[], &TypedAsk::default()).await;
        let e = done.out.expect_err("iOS sets no text");
        assert_eq!((e.code, e.cause), (FailureCode::DriverError, Cause::Flow));
        assert_eq!(done.fills, Vec::new(), "{into:?}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn android_records_what_it_sent_and_nothing_refused_before() {
    let matched = || {
        ok(
            json!({"ok": true, "method": "setText", "readOutcome": "matched",
            "beforeLength": 0, "heldLength": 7, "typedLength": 7, "focusJudged": "in"}),
        )
    };
    let broken = || Answer::new("500 Internal Server Error", r#"{"error":"boom"}"#);
    let mut walked = 0;
    for into in [Into::Named, Into::Place] {
        for (what, answer, passes, recorded) in [
            ("set", matched(), true, 1),
            ("sent, and its answer failed", broken(), false, 1),
            ("refused before it was sent", elsewhere("other"), false, 0),
        ] {
            let answers = [emptied(), ("/input-text", answer)];
            let ask = TypedAsk::default();
            let done = set(Platform::Android, into, &answers, &ask).await;
            assert_eq!(done.sent, 1, "{into:?} {what}");
            assert_eq!(done.out.is_ok(), passes, "{into:?} {what}: {:?}", done.out);
            assert_eq!(done.fills.len(), recorded, "{into:?} {what}");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[tokio::test]
async fn a_secret_in_the_name_of_the_field_is_not_kept_by_the_ledger() {
    let secret = TypedAsk {
        secret: true,
        ..TypedAsk::default()
    };
    let app = |id: &str| smix_sdk::id(id);
    let (port, _) = runner(&[], Answer::new("500 Internal Server Error", "{}"));
    for (ask, hint) in [(&secret, "***"), (&TypedAsk::default(), SECRET)] {
        let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        let (device, _) = crate::switch_injection::RecordingDevice::new();
        let app_on = App::new_with(Box::new(AndroidDriver::new(client)), Box::new(device));
        let _ = app_on
            .fill_with(&app(SECRET), SECRET, ask, Duration::ZERO)
            .await;
        let kept = format!("{:?}", app_on.issued_actions());
        assert!(kept.contains(hint), "{kept}");
    }
}

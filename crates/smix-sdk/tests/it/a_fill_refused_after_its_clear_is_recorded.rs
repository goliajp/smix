//! The deletes of a fill's clear are keys smix sent: a named fill refused
//! after them is in the ledger, or the focus change its tap made reads as
//! somebody else's. One refused before any key is not, unless the failure is
//! a driver error: its tap went out.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::{Answer, runner};
use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, SimctlDriver};
use smix_error::FailureCode;
use smix_sdk::{App, HttpRunnerClient, IssuedKind};
use std::time::Duration;

const LOOK: Duration = Duration::from_secs(1);

fn ok(body: &Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

/// The runner answers a typing request that found no field with a 500.
fn answered(body: &Value) -> Answer {
    match body["error"].as_str() {
        Some("no_focused_field") => Answer::new("500 Internal Server Error", body.to_string()),
        _ => ok(body),
    }
}

fn elsewhere() -> Value {
    json!({"ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": {"identifier": "other", "type": "textField", "frame": [10, 20, 100, 50]}})
}

/// A clear read empty that deleted what the field held `clears` times.
fn emptied(clears: u32) -> Value {
    let method = if clears == 0 {
        "already-empty"
    } else {
        "key-events"
    };
    json!({"ok": true, "status": "ok", "method": method, "clears": clears, "held": 0,
        "beforeLength": 3 * clears, "focusJudged": "in"})
}

fn lost(word: &str) -> Value {
    json!({"ok": false, "status": word, "method": "key-events", "deletes": 16, "clears": 2,
        "beforeLength": 9, "focusJudged": "in", "saw": "it was being cleared"})
}

struct Row {
    what: &'static str,
    answers: Vec<(&'static str, Value)>,
    code: FailureCode,
    has_a_reading: bool,
    recorded: usize,
}

async fn holds(row: &Row) {
    let [tree, tap] = email_on_screen();
    let display = json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0});
    let mut paths = vec![tree, tap, ("/display", ok(&display))];
    paths.extend(
        row.answers
            .iter()
            .map(|(path, body)| (*path, answered(body))),
    );
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = if row.answers[0].0 == "/fill" {
        Box::new(SimctlDriver::new(client))
    } else {
        Box::new(AndroidDriver::new(client))
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(driver, Box::new(device)).with_udid("UDID-TEST");
    let what = row.what;
    let e = app
        .fill(&email(), "abc", LOOK)
        .await
        .expect_err("every row is refused");
    let log = asked.lock().expect("log");
    let sent: Vec<&str> = log
        .iter()
        .map(|(path, _)| path.as_str())
        .filter(|path| matches!(*path, "/fill" | "/clear-text" | "/input-text"))
        .collect();
    let want: Vec<&str> = row.answers.iter().map(|(path, _)| *path).collect();
    assert_eq!(sent, want, "{what}");
    assert_eq!(e.code, row.code, "{what}: {}", e.message);
    assert_eq!(
        e.typed.is_some(),
        row.has_a_reading,
        "{what}: {}",
        e.message
    );
    let issued = app.issued_actions();
    let fills = issued.iter().filter(|a| a.kind == IssuedKind::Fill).count();
    assert_eq!(fills, row.recorded, "{what}: {issued:?}");
}

#[tokio::test]
async fn a_refused_fill_is_recorded_when_its_clear_sent_keys() {
    let row = |what, answers, code, has_a_reading, recorded| Row {
        what,
        answers,
        code,
        has_a_reading,
        recorded,
    };
    let not_found = FailureCode::ElementNotFound;
    let failed = FailureCode::AssertionFailed;
    let full = json!({"ok": false, "error": "field_not_empty", "masked": false, "clears": 2,
        "beforeLength": 3, "remainsLength": 1, "remainsText": "x", "focusJudged": "in"});
    let not_seen = json!({"ok": false, "error": "focus_not_seen", "waitedMs": 6000});
    let no_field = json!({"error": "no_focused_field", "message": "no field holds the focus"});
    let cleared_then = |clears| {
        vec![
            ("/clear-text", emptied(clears)),
            ("/input-text", elsewhere()),
        ]
    };
    let rows = [
        row(
            "iOS, left full by its clear",
            vec![("/fill", full)],
            failed,
            true,
            1,
        ),
        row(
            "iOS, no focus, no key",
            vec![("/fill", not_seen)],
            not_found,
            false,
            0,
        ),
        row(
            "Android, refused after its clear",
            cleared_then(1),
            not_found,
            true,
            1,
        ),
        row(
            "Android, found empty, then refused",
            cleared_then(0),
            not_found,
            false,
            0,
        ),
        row(
            // no key went out, but the tap did, and that is what the entry covers
            "Android, found empty, then no field to type into",
            vec![("/clear-text", emptied(0)), ("/input-text", no_field)],
            FailureCode::DriverError,
            false,
            1,
        ),
        row(
            "Android, refused before its clear",
            vec![("/clear-text", elsewhere())],
            not_found,
            false,
            0,
        ),
        row(
            "Android, the focus left during the clear",
            vec![("/clear-text", lost("focus_left"))],
            failed,
            false,
            1,
        ),
        row(
            "Android, the field left during the clear",
            vec![("/clear-text", lost("field_left"))],
            failed,
            false,
            1,
        ),
    ];
    let mut walked = 0;
    for row in &rows {
        holds(row).await;
        walked += 1;
    }
    assert_eq!(walked, 8);
}

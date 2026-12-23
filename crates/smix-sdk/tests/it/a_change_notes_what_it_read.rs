//! A method that changes something and reads it back notes what it read in
//! `App::last_read`: a change read otherwise is also its `Err`, with the value
//! read; one that could not be read leaves the method `Ok`.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::Answer;
use smix_sdk::{
    App, Cause, FailureCode, HttpRunnerClient, MaestroOrientation, ReadNote, ReadOutcome,
    ReadValue, SimctlClient, SimctlDriver,
};
use std::time::Duration;

const TURN: &str = "/set-orientation";

/// An app whose runner answers its turns with `turns`, in order, and its
/// fills with `fill`.
fn app_answering(turns: &[&str], fill: serde_json::Value) -> App {
    let mut paths: Vec<(&str, Answer)> = turns
        .iter()
        .map(|t| (TURN, Answer::new("200 OK", *t)))
        .collect();
    paths.extend(email_on_screen());
    paths.push(("/fill", Answer::new("200 OK", fill.to_string())));
    let (port, _) = crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    App::new(SimctlDriver::new(client), SimctlClient::new())
}

fn turning(turns: &[&str]) -> App {
    app_answering(turns, serde_json::json!({}))
}

const OTHERWISE: &str =
    r#"{"ok":false,"orientation":"landscapeLeft","read":"portrait","previousRead":"portrait"}"#;
const ONCE: &str = r#"{"ok":false,"orientation":"landscapeLeft","read":"portrait"}"#;
const TURNING: &str = r#"{"ok":false,"orientation":"landscapeLeft","read":"portrait","previousRead":"landscapeRight"}"#;
const AS_ASKED: &str = r#"{"ok":true,"orientation":"landscapeLeft","read":"landscapeLeft"}"#;

async fn turn(app: &App) -> Result<(), smix_sdk::ExpectationFailure> {
    app.set_orientation(MaestroOrientation::LandscapeLeft).await
}

fn noted(app: &App) -> ReadNote {
    app.last_read().expect("the turn read the device back")
}

#[tokio::test]
async fn a_change_read_otherwise_fails_with_the_value_read() {
    let app = turning(&[OTHERWISE]);
    let failed = turn(&app).await.expect_err("portrait is not landscape");
    assert_eq!(
        failed.code,
        FailureCode::AssertionFailed,
        "{}",
        failed.message
    );
    assert_eq!(failed.cause, Cause::Device, "{}", failed.message);
    assert_eq!(failed.read, Some(ReadValue::word("portrait")));
    let note = noted(&app);
    assert_eq!(note.outcome, ReadOutcome::Differs);
    assert_eq!(note.read, failed.read);
    let json = serde_json::to_value(&failed).expect("serializes");
    assert_eq!(json["read"], "portrait", "{json}");
}

#[tokio::test]
async fn a_change_not_read_passes_and_says_so_without_a_value() {
    let app = turning(&[ONCE]);
    turn(&app).await.expect("one read is no verdict");
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome, &note.read, &note.last_reads),
        ("set_orientation", ReadOutcome::Unread, &None, &None)
    );
    assert!(note.why.is_some_and(|why| why.contains("portrait")));
}

#[tokio::test]
async fn a_change_still_changing_keeps_its_last_two_reads_older_first() {
    let app = turning(&[TURNING]);
    turn(&app)
        .await
        .expect("a device still turning is not read");
    let note = noted(&app);
    assert_eq!(note.outcome, ReadOutcome::Unread);
    assert_eq!(
        note.last_reads,
        Some([
            ReadValue::word("landscapeRight"),
            ReadValue::word("portrait")
        ])
    );
}

#[tokio::test]
async fn a_change_read_as_asked_says_matched() {
    let app = turning(&[AS_ASKED]);
    assert_eq!(app.last_read(), None, "nothing was changed yet");
    turn(&app).await.expect("read as asked");
    let note = noted(&app);
    assert_eq!((note.outcome, note.why), (ReadOutcome::Matched, None));
}

#[tokio::test]
async fn the_next_change_replaces_the_note() {
    let app = turning(&[ONCE, AS_ASKED]);
    turn(&app).await.expect("unread");
    assert_eq!(noted(&app).outcome, ReadOutcome::Unread);
    turn(&app).await.expect("read as asked");
    assert_eq!(noted(&app).outcome, ReadOutcome::Matched);
}

#[tokio::test]
async fn a_fill_notes_its_own_reading() {
    let app = app_answering(
        &[],
        serde_json::json!({"ok": true, "readOutcome": "matched", "masked": false,
            "typedLength": 3, "beforeLength": 0, "heldLength": 3, "focusJudged": "in"}),
    );
    let read = app
        .fill(&email(), "abc", Duration::from_secs(1))
        .await
        .expect("matched");
    let note = noted(&app);
    assert_eq!((note.verb, note.outcome), ("fill", read.read_outcome()));
    assert_eq!(note.why.as_deref(), read.why());
    assert_eq!(note.read, read.read_value());
}

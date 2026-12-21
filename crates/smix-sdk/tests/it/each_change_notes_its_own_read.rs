//! Each `App` method that changes something and reads it back notes its own
//! reading under its own name, and a method that fails before it reads
//! leaves no note from the call before it.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::{Answer, runner};
use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, PlaceTap, Platform, SimctlDriver};
use smix_sdk::{
    App, FailureCode, HttpRunnerClient, KeyAsked, MaestroOrientation, ReadNote, ReadOutcome,
    ReadValue, TypedAsk,
};
use std::time::Duration;

const LOOK: Duration = Duration::from_secs(1);

fn ok(body: Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

/// An app on `platform` whose screen holds the field "email" and whose
/// runner answers each of `answers`.
fn app_on(platform: Platform, answers: &[(&'static str, Answer)]) -> App {
    let [tree, tap] = email_on_screen();
    let display = json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0});
    // a path listed twice is answered in order: the test's answers first
    let mut paths = answers.to_vec();
    paths.extend([tree, tap, ("/display", ok(display))]);
    let (port, _) = runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = match platform {
        Platform::Ios => Box::new(SimctlDriver::new(client)),
        Platform::Android => Box::new(AndroidDriver::new(client)),
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    App::new_with(driver, Box::new(device)).with_udid("UDID-TEST")
}

fn noted(app: &App) -> ReadNote {
    app.last_read().expect("the method read its change back")
}

fn matched_typing() -> Answer {
    ok(
        json!({"ok": true, "method": "setText", "readOutcome": "matched", "masked": false,
        "beforeLength": 0, "heldLength": 3, "typedLength": 3, "focusJudged": "in"}),
    )
}

fn emptied() -> (&'static str, Answer) {
    let body = json!({"ok": true, "status": "ok", "method": "key-events", "clears": 1,
        "held": 0, "beforeLength": 5, "focusJudged": "in"});
    ("/clear-text", ok(body))
}

/// What the runner answers a tap with: the touch went to `identifier`.
fn landed_on(identifier: &str, y: f64) -> (&'static str, Answer) {
    let tapped = json!({"ok": true, "chain": [{
        "identifier": identifier, "label": "", "frame": {"x": 0.0, "y": y, "w": 1.0, "h": 1.0}
    }]});
    ("/tap-at-norm-coord", ok(tapped))
}

#[tokio::test]
async fn a_turn_that_fails_before_it_reads_leaves_no_note() {
    let app = app_on(
        Platform::Ios,
        &[
            ("/fill", matched_typing()),
            ("/set-orientation", Answer::new("200 OK", "").hangs_up()),
        ],
    );
    app.fill(&email(), "abc", LOOK).await.expect("matched");
    assert_eq!(noted(&app).verb, "fill");
    app.set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect_err("the runner hung up on the turn");
    assert_eq!(app.last_read(), None, "the turn read nothing");
}

#[tokio::test]
async fn a_tap_notes_where_it_landed_and_a_miss_is_read_otherwise() {
    let app = app_on(Platform::Ios, &[]);
    app.tap(&email(), LOOK).await.expect("landed on the field");
    let note = noted(&app);
    assert_eq!((note.verb, note.outcome), ("tap", ReadOutcome::Matched));

    let app = app_on(Platform::Ios, &[landed_on("elsewhere", 700.0)]);
    let missed = app.tap(&email(), LOOK).await.expect_err("landed elsewhere");
    assert_eq!(missed.code, FailureCode::TapMissed, "{}", missed.message);
    assert_eq!(missed.read, Some(ReadValue::flag(false)));
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome, &note.read),
        ("tap", ReadOutcome::Differs, &missed.read)
    );
    assert!(
        note.why.is_some_and(|why| why.contains(&missed.message)),
        "the note says the miss"
    );
}

#[tokio::test]
async fn a_tap_then_capture_notes_where_it_landed() {
    let frame = ("/screenshot", Answer::bytes("200 OK", b"\x89PNG".to_vec()));
    let app = app_on(Platform::Ios, std::slice::from_ref(&frame));
    app.tap_then_capture(&email(), LOOK).await.expect("landed");
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome),
        ("tap_then_capture", ReadOutcome::Matched)
    );

    let app = app_on(Platform::Ios, &[landed_on("elsewhere", 700.0), frame]);
    let missed = app
        .tap_then_capture(&email(), LOOK)
        .await
        .expect_err("landed elsewhere");
    assert_eq!(missed.code, FailureCode::TapMissed, "{}", missed.message);
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome, note.read),
        (
            "tap_then_capture",
            ReadOutcome::Differs,
            Some(ReadValue::flag(false))
        )
    );
}

#[tokio::test]
async fn a_key_notes_what_the_runner_saw_after_it() {
    let back: KeyAsked = "back".parse().expect("a key");
    let mut walked = 0;
    for (by, outcome) in [
        ("titleChanged", ReadOutcome::Matched),
        ("gaveUp", ReadOutcome::Unread),
    ] {
        let app = app_on(
            Platform::Android,
            &[("/back", ok(json!({"ok": true, "settledBy": by})))],
        );
        app.press_key_saying(&back, "back").await.expect("pressed");
        let note = noted(&app);
        assert_eq!((note.verb, note.outcome), ("press_key", outcome), "{by}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_clear_notes_what_the_field_read() {
    let app = app_on(Platform::Android, &[emptied()]);
    app.clear(&email(), LOOK).await.expect("emptied");
    let note = noted(&app);
    assert_eq!((note.verb, note.outcome), ("clear", ReadOutcome::Matched));
}

#[tokio::test]
async fn a_text_set_notes_its_reading_under_its_own_name() {
    let app = app_on(
        Platform::Android,
        &[emptied(), ("/input-text", matched_typing())],
    );
    let ask = TypedAsk::default();
    app.set_text(&email(), "abc", LOOK).await.expect("set");
    assert_eq!(noted(&app).verb, "set_text");
    app.fill_at((0.25, 0.5), "abc", &ask, PlaceTap::Make)
        .await
        .expect("typed");
    let note = noted(&app);
    assert_eq!((note.verb, note.outcome), ("fill_at", ReadOutcome::Matched));
    app.set_text_at((0.25, 0.5), "abc", &ask, PlaceTap::Make)
        .await
        .expect("set");
    assert_eq!(noted(&app).verb, "set_text_at");
}

#[tokio::test]
async fn a_paste_notes_its_typing_as_a_paste() {
    let app = app_on(Platform::Ios, &[("/fill", matched_typing())]);
    app.paste_text(Some("abc"), &TypedAsk::default())
        .await
        .expect("pasted");
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome),
        ("paste_text", ReadOutcome::Matched)
    );
}

#[tokio::test]
async fn an_android_turn_that_did_not_take_fails_with_the_rotation_read() {
    let did_not_take = |said: &str| {
        let body = format!(
            r#"{{"ok":false,"status":"rotation_did_not_take","error":"rotation_did_not_take","orientation":"landscapeLeft",{said},"saw":"w"}}"#
        );
        ("/set-orientation", Answer::new("200 OK", body))
    };
    let app = app_on(
        Platform::Android,
        &[did_not_take(r#""rotation":0,"previousRotation":0"#)],
    );
    let failed = app
        .set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect_err("rotation 0 is no landscape");
    assert_eq!(
        failed.code,
        FailureCode::AssertionFailed,
        "{}",
        failed.message
    );
    assert_eq!(failed.read, Some(ReadValue::of(0.into())));
    let note = noted(&app);
    assert_eq!(
        (note.verb, note.outcome, &note.read),
        ("set_orientation", ReadOutcome::Differs, &failed.read)
    );

    let app = app_on(Platform::Android, &[did_not_take(r#""rotation":-1"#)]);
    app.set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect("a rotation not read is no verdict");
    let note = noted(&app);
    assert_eq!((note.outcome, note.read), (ReadOutcome::Unread, None));
}

//! A fill of a declared secret that the runner fails or refuses says the
//! runner's word and none of its sentences, where the keys go in by
//! `/fill` and where the field is emptied first by `/clear-text`: what a
//! field held can be a part of the secret, which masking the secret
//! itself does not find.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::{Answer, runner};
use smix_driver::{AndroidDriver, Driver, SimctlDriver};
use smix_sdk::{App, HttpRunnerClient, TypedAsk};
use std::time::Duration;

const TYPED: &str = "hunter2";
const WORD: &str = "focus_left";
const SAW: &str = "typing hunter2 stopped; the field held hunt, drawn HUNT, when last read";
/// The part of [`SAW`] that masking [`TYPED`] leaves as it was.
const HELD: &str = "the field held hunt, drawn HUNT, when last read";

/// The two ways a runner says it did not do it: a 500, and an answer that
/// names its refusal and what it saw.
fn refusals() -> [(&'static str, Answer); 2] {
    let failed = serde_json::json!({"error": WORD, "message": SAW, "saw": SAW});
    let named = serde_json::json!({"ok": false, "error": WORD, "status": WORD, "saw": SAW});
    [
        (
            "a 500",
            Answer::new("500 Internal Server Error", failed.to_string()),
        ),
        ("a named refusal", Answer::new("200 OK", named.to_string())),
    ]
}

/// Everything a fill of the field "email" says when `route` answers
/// `answer`: the message, the hint, the suggestions, and the whole failure.
async fn said(route: &str, answer: Answer, ask: &TypedAsk) -> String {
    let [tree, tap] = email_on_screen();
    // an Android field is looked for with the display's size beside it
    let display = Answer::new(
        "200 OK",
        r#"{"width":390,"height":844,"pixelsPerPoint":1.0}"#,
    );
    let (port, asked) = runner(
        &[tree, tap, ("/display", display), (route, answer)],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = match route {
        "/fill" => Box::new(SimctlDriver::new(client)),
        "/clear-text" => Box::new(AndroidDriver::new(client)),
        other => panic!("no driver fills by {other}"),
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(driver, Box::new(device)).with_udid("UDID-TEST");
    let e = app
        .fill_with(&email(), TYPED, ask, Duration::from_secs(1))
        .await
        .expect_err("the runner did not do it");
    let log = asked.lock().expect("log");
    let count = |path: &str| log.iter().filter(|(p, _)| p == path).count();
    assert_eq!((count(route), count("/input-text")), (1, 0), "{route}");
    assert!(e.typed.is_none(), "{route}: {}", e.message);
    format!(
        "{}\n{:?}\n{:?}\n{}",
        e.message,
        e.hint,
        e.suggestions,
        serde_json::to_string(&e).expect("json")
    )
}

async fn a_secret_is_not_quoted_by(route: &str) {
    let secret = TypedAsk {
        reads: None,
        secret: true,
        ..TypedAsk::default()
    };
    for (how, answer) in refusals() {
        let said = said(route, answer, &secret).await;
        assert!(
            !said.to_lowercase().contains("hunt"),
            "{route}, {how}: {said}"
        );
        assert!(said.contains(WORD), "{route}, {how}: {said}");
    }
}

/// The pair: what the runner said of a text that is no secret is kept.
async fn other_text_is_told_as_the_runner_told_it_by(route: &str) {
    for (how, answer) in refusals() {
        let said = said(route, answer, &TypedAsk::default()).await;
        assert!(said.contains(HELD), "{route}, {how}: {said}");
        assert!(said.contains(WORD), "{route}, {how}: {said}");
    }
}

#[tokio::test]
async fn a_fill_route_that_fails_on_a_secret_quotes_no_part_of_it() {
    a_secret_is_not_quoted_by("/fill").await;
    other_text_is_told_as_the_runner_told_it_by("/fill").await;
}

#[tokio::test]
async fn a_clear_before_a_secret_that_fails_quotes_no_part_of_it() {
    a_secret_is_not_quoted_by("/clear-text").await;
    other_text_is_told_as_the_runner_told_it_by("/clear-text").await;
}

/// The pair: a clear that began and lost its field, counting its keys, is
/// the driver's to tell, and tells no part of the secret either.
#[tokio::test]
async fn a_clear_that_lost_its_field_before_a_secret_quotes_no_part_of_it() {
    let body = serde_json::json!({"ok": false, "status": WORD, "deletes": 16, "clears": 1,
        "beforeLength": 4, "focusJudged": "in", "saw": SAW});
    let lost = || Answer::new("200 OK", body.to_string());
    let secret = TypedAsk {
        secret: true,
        ..TypedAsk::default()
    };
    let quoted = said("/clear-text", lost(), &secret).await;
    assert!(!quoted.to_lowercase().contains("hunt"), "{quoted}");
    let plain = said("/clear-text", lost(), &TypedAsk::default()).await;
    assert!(plain.contains(HELD), "{plain}");
    for said in [quoted, plain] {
        assert!(
            said.contains("the field held 4 characters and was cleared 1 time(s)"),
            "{said}"
        );
    }
}

/// A declared secret the field reads otherwise leaves no part of it in the
/// value read either: the failure's `read` is the length the reading kept.
#[tokio::test]
async fn a_secret_read_otherwise_says_only_its_length() {
    let [tree, tap] = email_on_screen();
    let differs = serde_json::json!({"ok": false, "error": "text_did_not_land",
        "readOutcome": "differs", "masked": false, "typedLength": 9, "beforeLength": 0,
        "heldLength": 8, "heldText": "s3cretPI", "focusJudged": "in"});
    let (port, _) = runner(
        &[
            tree,
            tap,
            ("/fill", Answer::new("200 OK", differs.to_string())),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = App::new(SimctlDriver::new(client), smix_sdk::SimctlClient::new());
    let secret = TypedAsk {
        secret: true,
        ..TypedAsk::default()
    };
    let e = app
        .fill_with(&email(), "s3cretPIN", &secret, Duration::from_secs(1))
        .await
        .expect_err("the field read other text");
    assert_eq!(e.read, Some(smix_sdk::ReadValue::chars(8)), "{}", e.message);
    let said = format!("{e:?}\n{}", serde_json::to_string(&e).expect("json"));
    assert!(!said.to_lowercase().contains("s3cr"), "{said}");
}

//! A fill at a place is in the ledger when its keys went out, and one
//! refused before any key is not: its tap changed nothing to explain by a
//! fill. A secret typed there is not quoted by the refusal. Android clears
//! the field first, and a refusal there is the one the fill gives.

use crate::a_fill_returns_what_the_field_read::email_on_screen;
use crate::plain_runner::{Answer, runner};
use crate::tap_then_capture::node;
use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, Entry, PlaceTap, Platform, SimctlDriver};
use smix_error::FailureCode;
use smix_screen::Rect;
use smix_sdk::{App, ExpectationFailure, HttpRunnerClient, IssuedKind, TypedAsk, TypedRead};

const AT: (f64, f64) = (0.25, 0.5);
const TYPED: &str = "hunter2";

fn route(platform: Platform) -> &'static str {
    match platform {
        Platform::Ios => "/fill",
        Platform::Android => "/input-text",
    }
}

/// The three ways text is entered at a place.
const WAYS: [(Platform, Entry); 3] = [
    (Platform::Ios, Entry::Type),
    (Platform::Android, Entry::Type),
    (Platform::Android, Entry::Set),
];

/// A screen whose other field shows [`TYPED`].
fn screen() -> Value {
    let rect = |y, h| Rect {
        x: 0.0,
        y,
        w: 390.0,
        h,
    };
    let mut other = node("textField", Some("other"), rect(20.0, 50.0), vec![]);
    other.text = Some(TYPED.into());
    let screen = node("application", None, rect(0.0, 844.0), vec![other]);
    serde_json::to_value(screen).expect("json")
}

/// An Android clear that found the field empty.
fn found_empty() -> Value {
    json!({"ok": true, "status": "ok", "method": "already-empty", "clears": 0, "held": 0,
        "beforeLength": 0, "focusJudged": "inBox"})
}

/// What entering [`TYPED`] at [`AT`] gave when the runner answers `body`,
/// Android's clear first being answered `body` too when it is a refusal,
/// and how many fills the ledger then holds.
async fn entered(
    (platform, entry): (Platform, Entry),
    body: &Value,
    ask: &TypedAsk,
) -> (Result<TypedRead, ExpectationFailure>, usize) {
    let ok = |body: &Value| Answer::new("200 OK", body.to_string());
    let [_, tap] = email_on_screen();
    let display = json!({"width": 390, "height": 844, "pixelsPerPoint": 1.0});
    let refused = body["ok"] == false;
    let clear = if refused { body.clone() } else { found_empty() };
    let (port, asked) = runner(
        &[
            ("/tree", ok(&screen())),
            tap,
            ("/display", ok(&display)),
            ("/clear-text", ok(&clear)),
            (route(platform), ok(body)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let driver: Box<dyn Driver> = match platform {
        Platform::Ios => Box::new(SimctlDriver::new(client)),
        Platform::Android => Box::new(AndroidDriver::new(client)),
    };
    let (device, _) = crate::switch_injection::RecordingDevice::new();
    let app = App::new_with(driver, Box::new(device)).with_udid("UDID-TEST");
    let out = match entry {
        Entry::Type => app.fill_at(AT, TYPED, ask, PlaceTap::Make).await,
        Entry::Set => app.set_text_at(AT, TYPED, ask, PlaceTap::Make).await,
    };
    let log = asked.lock().expect("log");
    let sent = log.iter().filter(|(p, _)| p == route(platform)).count();
    // a refused clear sends nothing more
    let want = usize::from(platform == Platform::Ios || !refused);
    assert_eq!(sent, want, "{platform:?} {entry:?}: {log:?}");
    let issued = app.issued_actions();
    let fills = issued.iter().filter(|a| a.kind == IssuedKind::Fill).count();
    (out, fills)
}

fn elsewhere() -> Value {
    json!({"ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": {"identifier": "other", "type": "textField", "frame": [0, 20, 390, 50]}})
}

#[tokio::test]
async fn a_place_fill_refused_before_any_key_is_not_recorded_and_one_that_typed_is() {
    let typed = json!({"ok": true, "method": "setText", "readOutcome": "matched",
        "beforeLength": 0, "heldLength": 7, "typedLength": 7, "focusJudged": "inBox"});
    let ask = TypedAsk::default();
    let mut walked = 0;
    for way in WAYS {
        let (out, fills) = entered(way, &elsewhere(), &ask).await;
        let e = out.expect_err("the focus was in another field");
        assert_eq!(e.code, FailureCode::ElementNotFound, "{way:?}: {e}");
        assert!(e.typed.is_none(), "{way:?}: {e:?}");
        assert_eq!(fills, 0, "{way:?}: refused before any key");

        let (out, fills) = entered(way, &typed, &ask).await;
        out.expect("the text went in");
        assert_eq!(fills, 1, "{way:?}: typed");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

#[tokio::test]
async fn a_place_fill_refused_with_a_secret_shows_no_secret() {
    // the refusal lists the elements on the screen, one of which shows the text
    let answer = elsewhere();
    let shown = |e: &ExpectationFailure| {
        format!(
            "{}\n{e:?}\n{}",
            e.message,
            serde_json::to_string(e).expect("json")
        )
    };
    let secret = TypedAsk {
        secret: true,
        ..TypedAsk::default()
    };
    let mut walked = 0;
    for way in WAYS {
        let (out, _) = entered(way, &answer, &secret).await;
        let quoted = shown(&out.expect_err("refused"));
        assert!(!quoted.contains(TYPED), "{way:?}: {quoted}");
        assert!(quoted.contains("***"), "{way:?}: {quoted}");
        // the pair: a text that is no secret is shown
        let (out, _) = entered(way, &answer, &TypedAsk::default()).await;
        let plain = shown(&out.expect_err("refused"));
        assert!(plain.contains(TYPED), "{way:?}: {plain}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

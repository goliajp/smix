//! The driver's hint names `with_force_key_events(true)`; `key_events_hint` has each
//! surface name its own way to ask, and none on Android, where the option
//! does not change whether the focus is checked. `clear_with` carries the
//! ask to the one request it is for.

use crate::a_fill_returns_what_the_field_read::{email, email_on_screen};
use crate::plain_runner::{Answer, Asked};
use smix_driver::Platform;
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver, TypedAsk, key_events_hint};
use std::time::Duration;

const LOOK: Duration = Duration::from_secs(1);

fn app_answering(clear: Answer, fill: Answer) -> (Asked, App) {
    let [tree, tap] = email_on_screen();
    let paths = [tree, tap, ("/clear", clear), ("/fill", fill)];
    let (port, asked) = crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

fn json(body: &serde_json::Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

#[tokio::test]
async fn each_refusal_for_the_focus_names_the_surface_s_own_option_on_ios_only() {
    let not_seen = json(&serde_json::json!({"ok": false, "error": "focus_not_seen",
        "waitedMs": 6000, "saw": "no element held the keyboard focus for 6 s"}));
    let not_found = Answer::new(
        "404 Not Found",
        r#"{"ok":false,"error":"not_found","saw":"nothing had the focus"}"#,
    );
    let mut walked = 0;
    for answer in [not_seen, not_found] {
        let (_, app) = app_answering(answer.clone(), answer);
        let failure = app
            .fill(&email(), "abc", LOOK)
            .await
            .expect_err("no focus, so nothing typed");
        let drivers = failure.hint.clone().expect("the driver's hint");
        let own = drivers.matches("use `with_force_key_events(true)`: ");
        assert_eq!(own.count(), 1, "{drivers}");
        assert_eq!(drivers.matches("--force-key-events").count(), 0);

        let ios = key_events_hint(failure.clone(), Platform::Ios, Some("set forceKeyEvents"));
        let hint = ios.hint.expect("a hint");
        assert_eq!(hint.matches("with_force").count(), 0, "{hint}");
        assert_eq!(hint.matches(" set forceKeyEvents: ").count(), 1, "{hint}");
        assert!(hint.ends_with("old text may remain."), "{hint}");

        let android = key_events_hint(failure, Platform::Android, Some("set forceKeyEvents"));
        let hint = android.hint.expect("a hint");
        assert_eq!(hint.to_lowercase().matches("key").count(), 0, "{hint}");
        assert!(hint.ends_with("the screen was still loading."), "{hint}");
        assert!(drivers.starts_with(&hint), "{hint}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_hint_that_names_no_option_is_left_as_it_is() {
    let label = json(
        &serde_json::json!({"ok": false, "error": "focus_not_in_target",
        "tappedTakesText": false, "waitedMs": 6000}),
    );
    let (_, app) = app_answering(label.clone(), label);
    let failure = app
        .fill(&email(), "abc", LOOK)
        .await
        .expect_err("what was tapped takes no text");
    let hint = failure.hint.clone();
    assert!(
        hint.as_deref()
            .is_some_and(|h| h.contains("name the field itself"))
    );
    for platform in [Platform::Ios, Platform::Android] {
        let after = key_events_hint(failure.clone(), platform, Some("set forceKeyEvents"));
        assert_eq!(after.hint, hint);
    }
}

#[tokio::test]
async fn a_clear_asked_with_key_events_is_one_request_in_that_mode() {
    let emptied = serde_json::json!({"ok": true, "readOutcome": "matched", "masked": false,
        "beforeLength": 7, "heldLength": 0, "focusJudged": "in"});
    let (asked, app) = app_answering(json(&emptied), json(&emptied));
    let forced = TypedAsk {
        key_events: true,
        ..TypedAsk::default()
    };
    app.clear_with(&email(), &forced, LOOK)
        .await
        .expect("cleared in key-events mode");
    let plain = app.clear(&email(), LOOK).await.expect("cleared");
    assert_eq!(plain.before.map(|held| held.chars), Some(7));
    let modes = asked.modes();
    let clears: Vec<_> = asked
        .methods()
        .iter()
        .zip(&modes)
        .filter(|(what, _)| *what == "POST /clear")
        .map(|(_, mode)| mode.clone())
        .collect();
    assert_eq!(clears, [Some("key-events".to_string()), None]);
    assert_eq!(modes.iter().flatten().count(), 1, "{modes:?}");
}

#[tokio::test]
async fn a_clear_in_key_events_mode_whose_focus_was_not_seen_in_the_field_is_unread() {
    let forced = TypedAsk {
        key_events: true,
        ..TypedAsk::default()
    };
    let mut walked = 0;
    for word in ["elsewhere", "tappedNotSeen", "noFocusSeen"] {
        // what a stand-in says that reads the field empty after the keys
        let emptied = serde_json::json!({"ok": true, "readOutcome": "matched",
            "masked": false, "beforeLength": 7, "heldLength": 0, "focusJudged": word});
        let (asked, app) = app_answering(json(&emptied), json(&emptied));
        let cleared = app
            .clear_with(&email(), &forced, LOOK)
            .await
            .expect("the option never refuses");
        let smix_sdk::ClearRead::Unread { reason, why } = &cleared.after else {
            panic!("{word}: {cleared:?}");
        };
        assert_eq!(reason, "focus_not_judged");
        assert!(why.ends_with("old text may remain in the field"), "{why}");
        assert_eq!(cleared.warning.as_deref(), Some(why.as_str()));
        let body = asked.lock().expect("the runner's log");
        let clear = body
            .iter()
            .find(|(path, _)| path == "/clear")
            .expect("a clear");
        assert!(clear.1["tapped"]["point"].is_array(), "{:?}", clear.1);
        walked += 1;
    }
    assert_eq!(walked, 3);
}

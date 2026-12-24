//! The tools' bodies on an `App` of an Android device, against a stand-in
//! runner. The port is not checked against adb here, so no adb is asked.

use super::bound_runner::{landed_on, screen};
use super::plain_runner::{Answer, Asked, runner};
use serde_json::json;
use smix_driver::{AndroidDriver, Platform};
use smix_mcp::timeout::{ASSERT_VISIBLE, DRAG, FILL, Honouring, LONG_PRESS, Look, TAP};
use smix_mcp::{bounded, diagnostic_refused, key_report, tap_report};
use smix_sdk::device_control::for_kind;
use smix_sdk::looked::ReadOnceAt;
use smix_sdk::{App, HttpRunnerClient, KeyAsked, Selector, TypedAsk, id, key_events_hint};
use smix_simctl::registry::DeviceKind;
use std::time::Duration;

const PACKAGE: &str = "com.example.app";

/// An Android app whose screen holds "go" and "there", and whose runner
/// answers the clear and the text of a
/// fill with these.
fn app_whose_fill(clear: Answer, typed: Answer) -> (Asked, App) {
    let (port, asked) = runner(
        &[
            ("/tree", screen(&["go", "there"])),
            ("/tap-at-norm-coord", landed_on("go")),
            ("/long-press-at-norm-coord", landed_on("go")),
            ("/clear-text", clear),
            ("/input-text", typed),
            (
                "/display",
                Answer::new(
                    "200 OK",
                    r#"{"width":1080,"height":2400,"pixelsPerPoint":2.625}"#,
                ),
            ),
        ],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let app = App::new_with(
        Box::new(AndroidDriver::new(client)),
        for_kind(DeviceKind::Emulator, "emulator-6610"),
    );
    (asked, app)
}

fn app() -> (Asked, App) {
    let cleared = Answer::new(
        "200 OK",
        r#"{"ok":true,"readOutcome":"matched","beforeLength":2,"heldLength":0,"focusJudged":"in"}"#,
    );
    let typed = Answer::new(
        "200 OK",
        r#"{"ok":true,"readOutcome":"matched","beforeLength":0,"heldLength":3,"typedLength":3,
            "masked":false,"identifiedBy":"identifier","focusJudged":"in"}"#,
    );
    app_whose_fill(cleared, typed)
}

fn look(row: &Honouring, sel: &Selector) -> Look {
    row.bound(Some(1000), sel).expect("an accepted bound")
}

fn key(name: &str) -> KeyAsked {
    name.parse().expect("a key smix knows")
}

fn asked_for(asked: &Asked, what: &str) {
    let methods = asked.methods();
    assert!(methods.iter().any(|m| m == what), "no {what}: {methods:?}");
}

#[tokio::test]
async fn every_way_to_act_and_look_reaches_the_android_runner() {
    let (go, there) = (id("go"), id("there"));
    let mut walked = 0;

    let (asked, on) = app();
    on.swipe_at_coord((0.5, 0.8), (0.5, 0.2))
        .await
        .expect("swiped");
    asked_for(&asked, "POST /swipe-at-norm-coord");
    walked += 1;

    let (asked, on) = app();
    bounded::drag(&on, &go, &there, (500, 800, 300), look(&DRAG, &go))
        .await
        .expect("dragged");
    asked_for(&asked, "POST /drag-at-norm-coord");
    walked += 1;

    let (asked, on) = app();
    bounded::long_press(&on, &id("go"), 500, look(&LONG_PRESS, &go))
        .await
        .expect("pressed");
    asked_for(&asked, "POST /long-press-at-norm-coord");
    walked += 1;

    let (asked, on) = app();
    let read = bounded::fill(&on, &go, "abc", &TypedAsk::default(), look(&FILL, &go))
        .await
        .expect("filled");
    asked_for(&asked, "POST /input-text");
    assert_eq!(
        read.read_outcome(),
        smix_runner_wire::ReadOutcome::Matched,
        "{read:?}"
    );
    walked += 1;

    for (name, route) in [("tab", "POST /press-key"), ("back", "POST /back")] {
        let (asked, on) = app();
        let said = key_report::press(&on, &key(name), name)
            .await
            .expect("pressed");
        asked_for(&asked, route);
        let fields = said.structured_content.expect("fields");
        assert_eq!(fields["verified"], false, "{name}: {fields}");
        walked += 1;
    }

    let (asked, on) = app();
    let bounded::Tapped::One(tapped, _) = bounded::tap(&on, &go, look(&TAP, &go))
        .await
        .expect("tapped")
    else {
        panic!("one target was tapped as a chain");
    };
    let methods = asked.methods();
    let taps = methods.iter().filter(|m| m.starts_with("POST /tap"));
    assert_eq!(taps.count(), 1, "{methods:?}");
    assert!(
        smix_mcp::read_back::ReadBack::of_touch(&tapped.verdict).is_verified(),
        "the runner said the touch landed: {tapped:?}"
    );
    walked += 1;

    let (asked, on) = app();
    bounded::assert_visible(&on, &go, look(&ASSERT_VISIBLE, &go))
        .await
        .expect("seen");
    asked_for(&asked, "GET /tree");
    walked += 1;

    assert_eq!(walked, 8);
}

#[tokio::test]
async fn attaching_to_an_android_app_sends_nothing_and_names_the_package() {
    let (asked, mut app) = app();
    if let Err(e) = app.attach_in_place(PACKAGE, true).await {
        panic!("{}", e.message);
    }
    assert_eq!(asked.methods(), Vec::<String>::new());
    app.tree().await.expect("the tree");
    assert_eq!(asked.bundles().last(), Some(&Some(PACKAGE.to_string())));
}

#[tokio::test]
async fn a_fill_that_fails_on_android_names_android_s_way() {
    let mut walked = 0;
    // the two refusals the Android runner's /clear-text has for a focus
    let elsewhere = json!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": { "identifier": "there", "type": "textField", "frame": [0.0, 0.0, 1.0, 1.0] },
    });
    let nowhere = json!({
        "ok": false, "status": "no_focused_field", "deletes": 0, "clears": 0, "held": -1,
        "saw": "no field that takes text held the focus",
    });
    for refusal in [elsewhere, nowhere] {
        let refusal = Answer::new("200 OK", refusal.to_string());
        let go = id("go");
        let (_, app) = app_whose_fill(refusal.clone(), refusal.clone());
        let failed = bounded::fill(&app, &go, "abc", &TypedAsk::default(), look(&FILL, &go))
            .await
            .expect_err("the runner refused");
        let (_, app) = app_whose_fill(refusal.clone(), refusal);
        let e = app
            .fill_with(&go, "abc", &TypedAsk::default(), Duration::from_secs(1))
            .await
            .expect_err("the runner refused");
        let e = key_events_hint(e, Platform::Android, Some("set forceKeyEvents"));
        let Some(hint) = &e.hint else {
            panic!("no hint: {e:?}");
        };
        assert!(
            failed.said.contains(hint.as_str()),
            "{hint}\n{}",
            failed.said
        );
        assert!(!failed.said.contains("forceKeyEvents"), "{}", failed.said);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn the_diagnostic_dump_refuses_android_by_name() {
    assert_eq!(
        diagnostic_refused(Platform::Android),
        Some(
            "smix_diagnostic_dump reads the iOS runner's /diagnostic/dump; the Android runner \
             has no such route. smix_session_state says what this session is bound to"
        )
    );
    assert_eq!(diagnostic_refused(Platform::Ios), None);
}

#[test]
fn a_verified_launch_on_android_says_read_once() {
    assert!(
        ReadOnceAt::McpLaunchApp.says_read_once(Platform::Android),
        "the shared table says smix_launch_app makes no read on Android"
    );
    let read = smix_mcp::read_back::ReadBack::from_verdict(Ok(()));
    let said = tap_report::acted("smix_launch_app", "launched", &read).expect("an answer");
    let said = tap_report::read_once(said, &read, ReadOnceAt::McpLaunchApp, Platform::Android);
    let fields = said.structured_content.expect("fields");
    assert_eq!(fields["readOnce"], true, "{fields}");
}

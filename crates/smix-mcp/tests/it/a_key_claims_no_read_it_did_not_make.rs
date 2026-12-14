//! `smix_press_key`'s answer for back and for an ordinary key, whole, on
//! each platform: it says what was read around the key, and nothing that
//! was not read.

use crate::plain_runner::{Answer, Asked, runner};
use smix_mcp::key_report;
use smix_sdk::{
    AndroidDriver, App, HttpRunnerClient, IosDeviceControl, KeyAsked, SimctlClient, SimctlDriver,
};

/// What every key on Android and every key but a device button on a
/// runner that reports no keyboard state answers.
const NOTHING_READ: &str = "a device button, a key on Android and a key on a device whose runner \
     reports no keyboard state leave nothing that can be read; on an iPhone or iPad the focused \
     element is read before and after the key";

fn client(paths: &[(&str, Answer)]) -> (HttpRunnerClient, Asked) {
    let (port, asked) = runner(paths, Answer::new("200 OK", r#"{"ok":true}"#));
    (
        HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}")),
        asked,
    )
}

/// An iPhone app on a runner that reports no keyboard state.
fn ios(paths: &[(&str, Answer)]) -> (App, Asked) {
    let no_state = ("/keyboard-state", Answer::new("404 Not Found", ""));
    let mut all = vec![no_state];
    all.extend(paths.iter().cloned());
    let (mut client, asked) = client(&all);
    client.set_session_id("test-session");
    (
        App::new(SimctlDriver::new(client), SimctlClient::new()),
        asked,
    )
}

pub(super) fn android(paths: &[(&str, Answer)]) -> (App, Asked) {
    let (client, asked) = client(paths);
    let device = Box::new(IosDeviceControl::new());
    (
        App::new_with(Box::new(AndroidDriver::new(client)), device),
        asked,
    )
}

/// The structured answer to `key` pressed in `app`.
pub(super) async fn pressed(app: &App, key: &str) -> serde_json::Value {
    let asked: KeyAsked = key.parse().expect("a key");
    let result = key_report::press(app, &asked, key)
        .await
        .unwrap_or_else(|e| panic!("{key}: {}", e.to_prompt()));
    result.structured_content.expect("fields")
}

#[tokio::test]
async fn an_ordinary_key_on_android_says_nothing_was_read() {
    let (app, asked) = android(&[]);
    let said = pressed(&app, "down").await;
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], NOTHING_READ, "{said}");
    assert_eq!(asked.methods(), ["POST /press-key"]);
}

#[tokio::test]
async fn an_ordinary_key_where_no_keyboard_state_is_reported_says_nothing_was_read() {
    let (app, asked) = ios(&[]);
    let said = pressed(&app, "down").await;
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], NOTHING_READ, "{said}");
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);
}

/// What the runner answers back with: `ok`, and the reading that settled
/// it where it names one.
fn settled(by: Option<&str>) -> Answer {
    let mut said = serde_json::json!({ "ok": true });
    if let Some(by) = by {
        said["settledBy"] = by.into();
    }
    Answer::new("200 OK", said.to_string())
}

/// back goes through the runner's back on either platform, and what the
/// runner saw after it is the answer.
#[tokio::test]
async fn back_is_read_from_what_the_runner_saw() {
    let cases = [
        (Some("titleChanged"), None),
        (Some("screenChanged"), None),
        (
            Some("noIdentity"),
            Some(
                "the runner did not see the screen change after the back press: it settled by \
                 noIdentity",
            ),
        ),
        (
            None,
            Some("the runner did not say what it saw after the back press"),
        ),
    ];
    let mut walked = 0;
    for (by, why) in cases {
        let platforms = [
            ("ios", ios(&[("/back", settled(by))])),
            ("android", android(&[("/back", settled(by))])),
        ];
        for (platform, (app, asked)) in platforms {
            let said = pressed(&app, "back").await;
            assert_eq!(
                said["verified"],
                why.is_none(),
                "{by:?} on {platform}: {said}"
            );
            match why {
                Some(why) => assert_eq!(said["why"], why, "{by:?} on {platform}: {said}"),
                None => assert!(said["why"].is_null(), "{by:?} on {platform}: {said}"),
            }
            assert_eq!(asked.methods(), ["POST /back"], "{by:?} on {platform}");
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
}

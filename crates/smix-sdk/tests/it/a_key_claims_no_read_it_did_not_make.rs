//! What `App::press_key_saying` hands back for back and for an ordinary
//! key, on each platform: what was read around the key, and nothing that
//! was not read.

use crate::plain_runner::{Answer, Asked, runner};
use smix_sdk::{
    AndroidDriver, App, HttpRunnerClient, IosDeviceControl, KeyAsked, SimctlClient, SimctlDriver,
};

fn client(paths: &[(&str, Answer)]) -> (HttpRunnerClient, Asked) {
    let (port, asked) = runner(paths, Answer::new("200 OK", r#"{"ok":true}"#));
    (
        HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}")),
        asked,
    )
}

/// An iPhone app on a runner that reports no keyboard state.
pub(super) fn ios(paths: &[(&str, Answer)]) -> (App, Asked) {
    let mut all = vec![("/keyboard-state", Answer::new("404 Not Found", ""))];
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

pub(super) fn key(key: &str) -> KeyAsked {
    key.parse().expect("a key")
}

#[tokio::test]
async fn an_ordinary_key_hands_back_nothing_read() {
    let (app, asked) = android(&[]);
    let pressed = app.press_key_saying(&key("down"), "down").await;
    assert_eq!(pressed.expect("pressed"), None);
    assert_eq!(asked.methods(), ["POST /press-key"]);

    let (app, asked) = ios(&[]);
    let pressed = app.press_key_saying(&key("down"), "down").await;
    let pressed = pressed.expect("pressed").expect("an iPhone key");
    assert_eq!(pressed.focus_moved(), None);
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);
}

#[tokio::test]
async fn back_sent_as_a_key_hands_back_nothing_read() {
    let (app, asked) = android(&[]);
    let pressed = app.press_key_saying(&key("back"), "back").await;
    assert_eq!(pressed.expect("pressed"), None);
    // the runner's back answers what it saw, and nothing here reads it
    assert_eq!(asked.methods(), ["POST /back"]);

    let (app, asked) = ios(&[]);
    let pressed = app.press_key_saying(&key("back"), "back").await;
    let pressed = pressed.expect("pressed").expect("an iPhone key");
    assert_eq!(
        pressed.focus_moved(),
        Some(Err(
            "back pressed as a key has no read-back: what the runner saw of the screen after it \
             is not read on this path"
                .into()
        ))
    );
    assert_eq!(asked.methods(), ["POST /back"]);
}

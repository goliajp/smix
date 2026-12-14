//! What `App::press_key_saying` hands back for back and for an ordinary
//! key, on each platform: what was read around the key, and nothing that
//! was not read.

use crate::plain_runner::{Answer, Asked, runner};
use smix_sdk::{
    AndroidDriver, App, HttpRunnerClient, IosDeviceControl, KeyAsked, KeyRead, SimctlClient,
    SimctlDriver,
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
    assert_eq!(pressed.expect("pressed"), KeyRead::Nothing);
    assert_eq!(asked.methods(), ["POST /press-key"]);

    let (app, asked) = ios(&[]);
    let pressed = app.press_key_saying(&key("down"), "down").await;
    let KeyRead::Key(pressed) = pressed.expect("pressed") else {
        panic!("an iPhone key hands back how it was sent");
    };
    assert_eq!(pressed.focus_moved(), None);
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

/// back goes through the runner's back on either platform and hands back
/// what the runner saw after it, judged the way every surface judges it.
#[tokio::test]
async fn back_hands_back_what_the_runner_saw() {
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
            let pressed = app.press_key_saying(&key("back"), "back").await;
            let KeyRead::Back(back) = pressed.expect("pressed") else {
                panic!("{by:?} on {platform}: back hands back what the runner saw");
            };
            assert_eq!(back.settled_by.as_deref(), by, "{platform}");
            let seen = back.seen().map_err(|not| not.why().to_owned());
            assert_eq!(
                seen,
                why.map_or(Ok(()), |w| Err(w.to_owned())),
                "{by:?} on {platform}"
            );
            assert_eq!(asked.methods(), ["POST /back"], "{by:?} on {platform}");
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
}

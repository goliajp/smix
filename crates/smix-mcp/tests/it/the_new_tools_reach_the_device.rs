//! The keyboard put away, the double tap and the opened URL, up to what they
//! send: the first two on both drivers against a stand-in runner, the URL
//! over stdio to an adb that writes down what it is told and fails, and to a
//! stand-in xcrun.

use super::a_fill_that_reads_other_text_is_an_error::{UDID, result, tool, unlaunched};
use super::bound_runner::{landed_on, node, screen};
use super::plain_runner::{Answer, Asked, runner};
use super::server::Server;
use serde_json::json;
use smix_mcp::timeout::DOUBLE_TAP;
use smix_mcp::{bounded, key_report};
use smix_sdk::device_control::for_kind;
use smix_sdk::{AndroidDriver, App, HttpRunnerClient, SimctlClient, SimctlDriver, id};
use smix_simctl::registry::DeviceKind;
use std::os::unix::fs::PermissionsExt;

const SERIAL: &str = "emulator-6600";

/// An app on `platform` whose runner answers `paths`, and `ok` to the rest.
fn app(platform: &str, paths: &[(&str, Answer)]) -> (Asked, App) {
    let (port, asked) = runner(paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let app = if platform == "ios" {
        client.set_session_id("test-session");
        App::new(SimctlDriver::new(client), SimctlClient::new())
    } else {
        App::new_with(
            Box::new(AndroidDriver::new(client)),
            for_kind(DeviceKind::Emulator, SERIAL),
        )
    };
    (asked, app)
}

fn with_keyboard() -> Answer {
    let keyboard = node("keyboard", None, 0.0, vec![]);
    let tree = node("application", None, 0.0, vec![keyboard]);
    Answer::new("200 OK", serde_json::to_string(&tree).expect("json"))
}

#[tokio::test]
async fn the_two_that_go_through_a_runner_reach_it_on_both_platforms() {
    let mut walked = 0;
    for platform in ["ios", "android"] {
        let (asked, on) = app(
            platform,
            &[("/tree", with_keyboard()), ("/tree", screen(&["go"]))],
        );
        let said = key_report::hide_keyboard(&on)
            .await
            .unwrap_or_else(|e| panic!("{platform}: {}", e.message));
        let methods = asked.methods();
        let told = methods.iter().filter(|m| m.starts_with("POST"));
        assert_eq!(
            told.collect::<Vec<_>>(),
            ["POST /hide-keyboard"],
            "{platform}"
        );
        assert_eq!(methods[0], "POST /hide-keyboard", "{platform}: {methods:?}");
        let read = methods.iter().filter(|m| *m == "GET /tree").count();
        assert_eq!(read, 2, "{platform}: {methods:?}");
        assert_eq!(
            said.structured_content.expect("fields"),
            json!({"ok": true, "verified": true, "why": null, "readOutcome": "matched",
                "readOnce": true}),
            "{platform}"
        );
        walked += 1;

        let (asked, on) = app(
            platform,
            &[
                ("/tree", screen(&["go"])),
                ("/find", Answer::new("200 OK", r#"{"found":true}"#)),
                (
                    "/display",
                    Answer::new(
                        "200 OK",
                        r#"{"width":1080,"height":2400,"pixelsPerPoint":2.625}"#,
                    ),
                ),
                ("/tap-at-norm-coord", landed_on("go")),
                ("/double-tap-at-norm-coord", landed_on("go")),
            ],
        );
        let go = id("go");
        let look = DOUBLE_TAP.bound(Some(1000), &go).expect("a bound");
        let tapped = bounded::double_tap(&on, &go, look)
            .await
            .unwrap_or_else(|e| panic!("{platform}: {}", e.said));
        assert!(matches!(tapped, bounded::Pressed::Element), "{platform}");
        let sent: Vec<(String, serde_json::Value)> = asked
            .lock()
            .expect("requests")
            .iter()
            .filter(|(path, _)| path.contains("tap"))
            .cloned()
            .collect();
        assert_eq!(sent.len(), 1, "{platform}: {sent:?}");
        let (path, body) = &sent[0];
        if platform == "ios" {
            assert_eq!(path, "/tap-at-norm-coord");
            assert_eq!(body["times"], 2, "{body}");
            assert_eq!(body["doubleTap"], true, "{body}");
        } else {
            assert_eq!(path, "/double-tap-at-norm-coord");
        }
        walked += 1;
    }
    assert_eq!(walked, 4);
}

#[tokio::test]
async fn a_keyboard_that_stays_fails_the_tool_and_a_tree_not_read_does_not() {
    let mut platforms = 0;
    for platform in ["ios", "android"] {
        let (_, on) = app(platform, &[("/tree", with_keyboard())]);
        let failed = key_report::hide_keyboard(&on)
            .await
            .expect_err("the keyboard stayed");
        assert!(
            failed.message.contains("still in the tree"),
            "{}",
            failed.message
        );
        let data = failed.data.expect("data");
        assert_eq!(data["readOutcome"], "differs", "{data}");
        assert_eq!(data["read"], true, "{data}");
        assert_eq!(data["verb"], "smix_hide_keyboard", "{data}");
        assert_eq!(data["cause"], "device", "{data}");

        let (_, on) = app(
            platform,
            &[("/tree", Answer::new("500 Internal Server Error", "{}"))],
        );
        let said = key_report::hide_keyboard(&on).await.expect("an answer");
        let said = said.structured_content.expect("fields");
        assert_eq!(said["verified"], false, "{said}");
        assert_eq!(said["readOutcome"], "unread", "{said}");
        assert!(said.get("readOnce").is_none(), "{said}");
        platforms += 1;
    }
    assert_eq!(platforms, 2);
}

#[tokio::test]
async fn a_keyboard_the_runner_could_not_close_is_an_error_with_its_cause() {
    let refused = r#"{"ok":false,"error":"keyboard_did_not_close"}"#;
    for platform in ["ios", "android"] {
        let (asked, on) = app(
            platform,
            &[
                ("/hide-keyboard", Answer::new("200 OK", refused)),
                ("/tree", with_keyboard()),
            ],
        );
        let failed = key_report::hide_keyboard(&on)
            .await
            .expect_err("the runner refused");
        assert_eq!(asked.methods()[0], "POST /hide-keyboard");
        let data = failed.data.expect("data");
        assert_eq!(data["ok"], false, "{data}");
        assert_eq!(data["verb"], "smix_hide_keyboard", "{data}");
        assert!(data["cause"].is_string(), "{data}");
        assert!(data.get("read").is_none(), "{data}");
    }
}

#[tokio::test]
async fn a_double_tap_at_a_place_goes_there_on_both_platforms() {
    let sel = smix_sdk::Selector::Point { nx: 0.5, ny: 0.25 };
    for (platform, route) in [
        ("ios", "/tap-at-norm-coord"),
        ("android", "/double-tap-at-norm-coord"),
    ] {
        let (asked, on) = app(platform, &[("/tree", screen(&["go"]))]);
        let look = DOUBLE_TAP.bound(None, &sel).expect("a bound");
        let tapped = bounded::double_tap(&on, &sel, look)
            .await
            .unwrap_or_else(|e| panic!("{platform}: {}", e.said));
        assert!(matches!(tapped, bounded::Pressed::Point), "{platform}");
        let log = asked.lock().expect("requests");
        let sent: Vec<_> = log
            .iter()
            .filter(|(path, _)| path.contains("tap"))
            .collect();
        assert_eq!(sent.len(), 1, "{platform}: {log:?}");
        assert_eq!(sent[0].0, route);
        assert_eq!(sent[0].1["nx"], 0.5, "{log:?}");
        assert_eq!(sent[0].1["ny"], 0.25, "{log:?}");
    }
}

#[test]
fn a_double_tap_takes_no_chain() {
    let mut server = Server::initialized();
    let chain = json!({"fallback": [{"id": "a"}, {"id": "b"}]});
    let e = server.tool_error("smix_double_tap", chain);
    assert_eq!(e["code"], -32602, "{e}");
    assert!(
        e["message"]
            .as_str()
            .is_some_and(|m| m.contains("not a fallback chain")),
        "{e}"
    );
}

#[test]
fn a_url_is_handed_to_adb_and_a_failure_says_its_cause() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let tools = machine.path().join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("the SDK's directory");
    let log = machine.path().join("adb.log");
    let adb = tools.join("adb");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 1\n",
        log.display()
    );
    std::fs::write(&adb, script).expect("write the stand-in");
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).expect("executable");
    let leases = smix_lease::store::LeaseDir::at(machine.path().join("leases"));
    smix_lease::store::record_boot(&leases, SERIAL, true).expect("record the boot");
    let home = machine.path().display().to_string();
    let mut server = Server::start_with(&[
        ("HOME", home.clone()),
        ("SMIX_MACHINE_DIR", home),
        (
            "ANDROID_HOME",
            machine.path().join("sdk").display().to_string(),
        ),
        ("SMIX_UDID", SERIAL.into()),
    ])
    .shaken();
    let url = json!({"url": "example://settings"});
    let e = server.tool_error("smix_open_url", url);
    drop(server);
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    let views: Vec<&str> = asked
        .lines()
        .filter(|line| line.contains("android.intent.action.VIEW"))
        .collect();
    assert_eq!(views.len(), 1, "{e}\n{asked}");
    assert!(views[0].contains(SERIAL), "{asked}");
    assert!(views[0].contains("example://settings"), "{asked}");
    assert_eq!(e["data"]["ok"], false, "{e}");
    assert_eq!(e["data"]["verb"], "smix_open_url", "{e}");
    assert!(e["data"]["cause"].is_string(), "{e}");
}

#[test]
fn an_opened_url_is_never_verified() {
    let (mut server, asked, machine) = unlaunched(vec![], true, true);
    let url = json!({"url": "https://example.com/a?b=1&c=2"});
    let (reply, _) = tool(&mut server, 2, "smix_open_url", url);
    drop(server);
    assert_eq!(
        result(&reply),
        &json!({"ok": true, "verified": false, "readOutcome": "unread",
            "why": "what a URL opens is the app's or the system's choice"}),
        "{reply}"
    );
    let called = std::fs::read_to_string(machine.path().join("xcrun.log")).expect("xcrun's log");
    let opened: Vec<&str> = called.lines().filter(|c| c.contains("openurl")).collect();
    assert_eq!(
        opened,
        [format!(
            "simctl openurl {UDID} https://example.com/a?b=1&c=2"
        )]
    );
    assert_eq!(asked.methods(), Vec::<String>::new());
}

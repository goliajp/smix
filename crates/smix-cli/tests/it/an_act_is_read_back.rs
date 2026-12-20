//! A touch, a key, a typed value: what the command reads after acting, and
//! what it says when that read disagrees or fails.

use super::a_changed_state_is_read_back::reason_of;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_from_the_tree::adb_reading_stay_awake;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};
use std::path::Path;
use std::process::Output;

pub(super) const RESULT_KEYS: [&str; 8] = [
    "after",
    "before",
    "device",
    "ok",
    "readOutcome",
    "verb",
    "verified",
    "why",
];

/// The result `smix <args> --json` printed, having exited as what it read
/// back says (see [`ended_as_read`]).
pub(super) fn result_of(m: &Path, args: &[&str], port: u16) -> serde_json::Value {
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    let said = ended_as_read(&out, &what, "");
    assert!(
        said.get("verified").is_some(),
        "`{what}` changes state and its result has no `verified`: {said}"
    );
    let mut keys = super::a_read_back_says_how_long_it_looked::result_keys(&said);
    without_failure_keys(&mut keys, &said);
    assert_eq!(keys, RESULT_KEYS, "`{what}`: {said}");
    assert_eq!(said["verb"], args[0], "`{what}`: {said}");
    said
}

/// The keys a failing `differs` has on every surface.
pub(super) const FAILING_DIFFERS: [&str; 5] = ["ok", "cause", "readOutcome", "verb", "read"];

/// The result `smix <args> --json` printed, having exited 1 because what
/// it read back differs from what was asked: the five keys every surface
/// gives such a failure, the value read, and the sentence beside it.
pub(super) fn failed_result_of(m: &Path, args: &[&str], port: u16) -> serde_json::Value {
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(1),
        "`{what}` read otherwise and did not exit 1: {}",
        text(&out)
    );
    let said = object(&out, &what);
    fails_on_what_it_read(&said, args[0]);
    let mut keys = super::a_read_back_says_how_long_it_looked::result_keys(&said);
    without_failure_keys(&mut keys, &said);
    assert_eq!(keys, RESULT_KEYS, "`{what}`: {said}");
    said
}

/// What `out` printed, having exited 1 exactly where what it read back
/// differs and no switch accepted that, and 0 with `ok` everywhere else;
/// `aside` follows the transcript when the exit code is the other one.
pub(super) fn ended_as_read(out: &Output, what: &str, aside: &str) -> serde_json::Value {
    let said = object(out, what);
    let fails = said["readOutcome"] == "differs" && said.get("allowedBy").is_none();
    assert_eq!(
        out.status.code(),
        Some(i32::from(fails)),
        "`{what}` did not end as what it read says: {}{aside}",
        text(out)
    );
    match said["verb"].as_str() {
        Some(verb) if fails => fails_on_what_it_read(&said, verb),
        _ => assert_eq!(said["ok"], true, "`{what}`: {said}"),
    }
    said
}

/// `keys` without the two a failing `differs` adds to a result.
pub(super) fn without_failure_keys(keys: &mut Vec<&str>, said: &serde_json::Value) {
    if said["ok"] == false {
        keys.retain(|key| !["cause", "read"].contains(key));
    }
}

/// What `verb` printed fails on a reading that differs.
pub(super) fn fails_on_what_it_read(said: &serde_json::Value, verb: &str) {
    for key in FAILING_DIFFERS {
        assert!(said.get(key).is_some(), "{key}: {said}");
    }
    assert_eq!(said["ok"], false, "{said}");
    assert_ne!(said["cause"], "unknown", "{said}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert_eq!(said["verb"], verb, "{said}");
    assert!(!said["read"].is_null(), "{said}");
    assert!(
        said["why"].as_str().is_some_and(|why| !why.is_empty()),
        "{said}"
    );
}

pub(super) fn ok() -> Answer {
    Answer::new("200 OK", r#"{"ok":true}"#)
}

/// A gesture that names nothing to read, on a runner that takes it, says
/// the table's sentence and nothing of its own.
#[test]
fn a_change_that_cannot_be_read_says_the_table_s_reason() {
    let m = machine("unread");
    let asked: [&[&str]; 6] = [
        &["hover", "--away", "--platform", "android"],
        &["swipe", "--direction", "up", "--platform", "ios"],
        &[
            "pinch",
            "point:50%,50%",
            "--from",
            "1",
            "--to",
            "2",
            "--platform",
            "ios",
        ],
        &["rotate-crown", "1", "--platform", "ios"],
        &[
            "drag",
            "point:20%,50%",
            "point:80%,50%",
            "--platform",
            "android",
        ],
        &["press-key", "enter", "--platform", "android"],
    ];
    let mut read = 0;
    for args in asked {
        let (port, _) = runner(&[], ok());
        let said = result_of(&m, args, port);
        assert_eq!(said["verified"], false, "{args:?}: {said}");
        assert_eq!(said["why"], reason_of(args[0]), "{args:?}: {said}");
        for null in ["device", "before", "after"] {
            assert!(said[null].is_null(), "{args:?} `{null}`: {said}");
        }
        read += 1;
    }
    assert_eq!(read, 6);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command addressed by its runner's port alone still acts on a device:
/// the one whose ledger records a running runner on that port.
#[test]
fn a_command_addressed_by_port_names_the_device_whose_runner_is_on_it() {
    let m = machine("by-port");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = adb_reading_stay_awake(bin.path(), "echo 1");
    let (port, _) = runner(&[], ok());
    let me = serde_json::to_value(smix_lease::store::identify_self()).expect("an identity");
    let ledger = serde_json::json!({
        "deviceId": EMULATOR,
        "holder": me,
        "acquiredAt": "2020-01-01T00:00:00+00:00",
        "heartbeatAt": "2020-01-01T00:00:00+00:00",
        "resources": [
            { "kind": "androidRunner", "port": port, "serial": EMULATOR, "proc": me },
        ],
    });
    std::fs::create_dir_all(m.join("leases")).expect("the machine dir is writable");
    std::fs::write(
        m.join("leases").join(format!("{EMULATOR}.json")),
        ledger.to_string(),
    )
    .expect("the machine dir is writable");
    let port = port.to_string();
    let args = [
        "swipe",
        "--direction",
        "up",
        "--platform",
        "android",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &args)
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env("HOME", &m)
        .current_dir(bin.path())
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix swipe --runner-port --json");
    assert_eq!(
        said["device"],
        serde_json::json!({ "id": EMULATOR, "kind": "emulator" }),
        "the ledger records a running runner for {EMULATOR} on port {port}: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

pub(super) fn settled(by: Option<&str>) -> Answer {
    let mut said = serde_json::json!({ "ok": true });
    if let Some(by) = by {
        said["settledBy"] = by.into();
    }
    Answer::new("200 OK", said.to_string())
}

/// A back press is verified when the runner read another screen after it.
/// A runner that waited without looking, or did not say what decided,
/// answers `ok` all the same, and that is not a screen seen to change.
#[test]
fn the_back_key_is_read_back() {
    let m = machine("back");
    let cases = [
        (Some("screenChanged"), "android", None),
        (Some("titleChanged"), "ios", None),
        (Some("sustainedAbsence"), "ios", Some("sustainedAbsence")),
        (Some("noIdentity"), "ios", Some("noIdentity")),
        (None, "ios", Some("did not say")),
        (None, "android", Some("did not say")),
    ];
    let mut read = 0;
    for (by, platform, why) in cases {
        let (port, asked) = runner(&[("/back", settled(by))], ok());
        let said = result_of(&m, &["press-key", "back", "--platform", platform], port);
        let asked = asked.methods();
        assert!(
            asked.contains(&"POST /back".to_string()),
            "{by:?} on {platform}: back was not pressed: {asked:?}"
        );
        assert_eq!(
            said["verified"],
            why.is_none(),
            "{by:?} on {platform}: {said}"
        );
        match why {
            Some(part) => assert!(
                said["why"].as_str().is_some_and(|w| w.contains(part)),
                "{by:?} on {platform}: the reason does not say `{part}`: {said}"
            ),
            None => assert!(said["why"].is_null(), "{by:?} on {platform}: {said}"),
        }
        read += 1;
    }
    assert_eq!(read, 6);
    std::fs::remove_dir_all(&m).unwrap();
}

/// What the Android runner answers to a resize: a window it did not find
/// staying is at the same bounds at its last two looks.
pub(super) fn window(ok: bool, width: u32, height: u32) -> Answer {
    let previous = serde_json::json!({ "widthDp": width, "heightDp": height, "sameBounds": true });
    let mut answer = serde_json::json!({ "ok": ok, "widthDp": width, "heightDp": height });
    if !ok {
        answer["previous"] = previous;
    }
    Answer::new("200 OK", answer.to_string())
}

/// The window was resized and reads back at another size: the command
/// fails, and says what it read instead.
#[test]
fn a_value_that_reads_back_different_is_not_verified_and_fails() {
    let m = machine("differs");
    let args = ["window-size", "1024x768", "--platform", "android"];
    let (port, _) = runner(&[("/window-size", window(false, 800, 600))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], false, "{said}");
    fails_on_what_it_read(&said, "window-size");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("800x600"),
        "the reason does not name the size read: {why}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "widthDp": 800, "heightDp": 600, "read": "runner-set-value" }),
        "{said}"
    );

    let (port, _) = runner(&[("/window-size", window(true, 1024, 768))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "widthDp": 1024, "heightDp": 768, "read": "runner-set-value" }),
        "{said}"
    );

    // a pixel off rounds to the same dp: the runner compared pixels and said no
    let (port, _) = runner(&[("/window-size", window(false, 1024, 768))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["verified"], false, "{said}");
    fails_on_what_it_read(&said, "window-size");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("pixel"),
        "the reason does not say the sizes differ in pixels: {why}"
    );

    // a runner that says nothing of its look before the last is not judged
    let once = r#"{"ok":false,"widthDp":800,"heightDp":600}"#;
    let (port, _) = runner(&[("/window-size", Answer::new("200 OK", once))], ok());
    let said = result_of(&m, &args, port);
    assert_eq!(said["readOutcome"], "unread", "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

pub(super) fn json(body: serde_json::Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

/// What a runner answers on a route it does not serve.
pub(super) fn absent() -> Answer {
    Answer::new("404 Not Found", r#"{"ok":false}"#)
}

pub(super) const BUTTON: &str = "btn_go";

/// An Android screen as the accessibility reader gives it: one app window
/// holding `children`.
pub(super) fn android_screen(children: serde_json::Value) -> Answer {
    let whole = serde_json::json!({ "x": 0, "y": 0, "w": 1080, "h": 2340 });
    let node = |raw: &str| {
        serde_json::json!({
            "rawType": raw, "bounds": whole, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
        })
    };
    let mut window = node("android.widget.FrameLayout");
    window["window"] =
        serde_json::json!({ "package": "jp.example.app", "kind": "application", "focused": true });
    window["children"] = children;
    let mut root = node("hierarchy");
    root["children"] = serde_json::json!([window]);
    json(root)
}

pub(super) fn button() -> serde_json::Value {
    serde_json::json!({
        "rawType": "android.widget.Button", "identifier": BUTTON,
        "bounds": { "x": 440, "y": 1100, "w": 200, "h": 140 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

/// An Android runner with no probe: its display, and each of `paths`.
pub(super) fn android_runner(paths: &[(&str, Answer)]) -> (u16, super::plain_runner::Asked) {
    let display = json(serde_json::json!({
        "width": 1080, "height": 2340, "pixelsPerPoint": 2.625
    }));
    let mut all = vec![("/display", display)];
    all.extend(paths.iter().cloned());
    runner(&all, absent())
}

/// What the runner says a touch was delivered to: every element under the
/// point, read after the touch went in.
pub(super) fn delivered_to(identifier: &str, uncertain: Option<&str>) -> Answer {
    let mut said = serde_json::json!({
        "ok": true,
        "chain": [{
            "identifier": identifier, "label": "",
            "frame": { "x": 440, "y": 1100, "w": 200, "h": 140 },
        }],
        "complete": true, "reader": "accessibility", "x": 540, "y": 1170,
    });
    if let Some(why) = uncertain {
        said["uncertain"] = why.into();
    }
    json(said)
}

/// A touch is verified by what the runner says it was delivered to, and a
/// delivery the runner could not be sure of is not a touch seen to land.
#[test]
fn a_touch_is_verified_by_what_it_was_delivered_to() {
    let m = machine("touch");
    let target = format!("id:{BUTTON}");
    let commands: [(&[&str], &str); 2] = [
        (&["tap", &target], "/tap-at-norm-coord"),
        (
            &["long-press", &target, "--duration-ms", "300"],
            "/long-press-at-norm-coord",
        ),
    ];
    let cases = [
        (delivered_to(BUTTON, None), None),
        (
            delivered_to("player_overlay", Some("a view decides for itself")),
            Some("player_overlay"),
        ),
    ];
    let mut read = 0;
    for (args, route) in commands {
        for (delivered, why) in &cases {
            let (port, asked) = android_runner(&[
                ("/tree", android_screen(serde_json::json!([button()]))),
                (route, delivered.clone()),
            ]);
            let mut line = args.to_vec();
            line.extend(["--platform", "android"]);
            let said = result_of(&m, &line, port);
            let asked = asked.methods();
            assert!(
                asked.contains(&format!("POST {route}")),
                "{args:?}: the touch was not sent: {asked:?}"
            );
            assert_eq!(said["verified"], why.is_none(), "{args:?}: {said}");
            match why {
                Some(part) => assert!(
                    said["why"].as_str().is_some_and(|w| w.contains(part)),
                    "{args:?}: the reason does not name `{part}`: {said}"
                ),
                None => assert!(said["why"].is_null(), "{args:?}: {said}"),
            }
            read += 1;
        }
    }
    assert_eq!(read, 4);
    std::fs::remove_dir_all(&m).unwrap();
}

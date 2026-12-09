//! A push that was handed over, and a notification that was opened.
//!
//! `sim push` printed `push:` and `sim notification tap` printed `opened:`
//! on paths no test ran with something there to push to or to open. Here
//! the payload reaches a stand-in `simctl` or `am`, and a notification is
//! touched on a stand-in runner, with what is read afterwards made to
//! agree and to disagree. Every identifier is of a made-up shape.

use super::a_device_change_is_read_back::{
    APP, Host, OFFLINE, listed, read_back, reason_of, result,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{android_runner, android_screen, json, ok};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json as object};
use std::path::Path;
use std::time::{Duration, Instant};

const TAP: &str = "POST /tap-at-norm-coord";
const TITLE: &str = "Order shipped";

/// `smix` on `host`, exited 0, with its result; the adb server's port is
/// one nothing listens on, so an adb server this machine runs is not asked.
pub(super) fn said(host: &Host, args: &[&str]) -> Value {
    let refused = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral")
        .local_addr()
        .expect("addr")
        .port();
    let mut line = args.to_vec();
    line.push("--json");
    let out = host
        .command(&line)
        .env("ANDROID_ADB_SERVER_PORT", refused.to_string())
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}\nadb was asked:\n{}",
        text(&out),
        host.asked().join("\n")
    );
    let said = result(&out, &what);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    said
}

fn payload(host: &Host, body: &Value) -> String {
    let file = host.at("payload.json");
    std::fs::write(&file, body.to_string()).expect("the temp dir is writable");
    file
}

/// A simulator's push is handed to `simctl push` without the key that
/// names the app, and the result says the table's reason: what the app
/// did with it is not smix's to read.
#[test]
fn a_push_simctl_took_says_the_table_s_reason() {
    let host = Host::new("push-ios");
    let got = host.at("pushed.json");
    host.xcrun(&format!(
        "simctl\\ get_app_container*) echo '/made-up/App.app'; exit 0;;\n\
         simctl\\ push*) cp \"$5\" '{got}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let file = payload(
        &host,
        &object!({
            "Simulator Target Bundle": APP,
            "aps": { "alert": "It is on its way" },
            "order": { "id": 7 },
        }),
    );
    let args = [
        "sim",
        "push",
        "--device",
        SIMULATOR,
        "--app",
        APP,
        "--payload",
        &file,
    ];
    let said = said(&host, &args);
    assert_eq!(said["verb"], "sim push", "{said}");
    assert_eq!(
        said["device"],
        object!({ "id": SIMULATOR, "kind": "simulator" }),
        "{said}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("sim push"), "{said}");
    assert!(said["after"].is_null(), "{said}");
    let asked = host.asked_xcrun();
    let pushes = asked
        .iter()
        .filter(|l| l.starts_with(&format!("simctl push {SIMULATOR} {APP} ")))
        .count();
    assert_eq!(pushes, 1, "{asked:?}");
    let pushed: Value =
        serde_json::from_slice(&std::fs::read(&got).expect("simctl was handed a file"))
            .expect("the payload simctl was handed");
    assert_eq!(
        pushed,
        object!({ "aps": { "alert": "It is on its way" }, "order": { "id": 7 } })
    );

    // a push simctl refuses prints no result
    host.xcrun(&format!(
        "simctl\\ get_app_container*) echo '/made-up/App.app'; exit 0;;\n\
         simctl\\ push*) echo 'a made-up refusal' >&2; exit 1;;\n{}",
        simulator(&host)
    ));
    let mut line = args.to_vec();
    line.push("--json");
    let out = host.run(&line);
    let refused = text(&out);
    assert_eq!(out.status.code(), Some(1), "{refused}");
    assert!(refused.contains("a made-up refusal"), "{refused}");
    assert!(!refused.contains("\"verified\""), "{refused}");
}

/// The arms of an emulator whose app takes FCM messages; `am broadcast`
/// answers with `broadcast`, a line of shell.
fn takes_fcm(broadcast: &str) -> String {
    format!(
        "{}\n\
         *pm\\ list\\ packages*) echo 'package:{APP}'; exit 0;;\n\
         *query-receivers*) echo '{APP}/com.google.firebase.iid.FirebaseInstanceIdReceiver'; exit 0;;\n\
         *su\\ 0\\ id\\ -u*) echo 0; exit 0;;\n\
         *am\\ broadcast*) {broadcast};;",
        listed()
    )
}

/// An emulator's push goes in as the broadcast Play services would send,
/// and is said to be handed over only when `am` says it completed.
#[test]
fn a_push_am_delivered_says_the_table_s_reason() {
    let host = Host::with_adb(
        "push-android",
        &takes_fcm("echo 'Broadcast completed: result=0'; exit 0"),
    );
    let file = payload(
        &host,
        &object!({ "notification": { "title": TITLE }, "data": { "order": "made-up-7" } }),
    );
    let args = [
        "sim",
        "push",
        "--device",
        EMULATOR,
        "--app",
        APP,
        "--payload",
        &file,
    ];
    let said = said(&host, &args);
    assert_eq!(said["verb"], "sim push", "{said}");
    assert_eq!(
        said["device"],
        object!({ "id": EMULATOR, "kind": "emulator" }),
        "{said}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("sim push"), "{said}");
    let broadcasts = |host: &Host| -> Vec<String> {
        host.asked()
            .into_iter()
            .filter(|l| l.contains("am broadcast"))
            .collect()
    };
    let sent = broadcasts(&host);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].contains("made-up-7") && sent[0].contains(APP),
        "the broadcast does not carry the payload to the app: {sent:?}"
    );

    let host = Host::with_adb("push-android-dropped", &takes_fcm("exit 0"));
    let file = payload(&host, &object!({ "data": { "order": "made-up-7" } }));
    let out = host.run(&[
        "sim",
        "push",
        "--device",
        EMULATOR,
        "--app",
        APP,
        "--payload",
        &file,
        "--json",
    ]);
    let dropped = text(&out);
    assert_eq!(broadcasts(&host).len(), 1, "{dropped}");
    assert_eq!(out.status.code(), Some(1), "{dropped}");
    assert!(!dropped.contains("\"verified\""), "{dropped}");
}

/// Runs `then` once the runner has been asked for a touch, or gives up
/// after a minute.
fn once_touched(asked: &Asked, then: impl FnOnce() + Send + 'static) {
    let asked = std::sync::Arc::clone(asked);
    std::thread::spawn(move || {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(60) {
            if asked.methods().iter().any(|m| m == TAP) {
                then();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
}

fn taps(asked: &Asked) -> usize {
    asked.methods().iter().filter(|m| *m == TAP).count()
}

/// One row of the shade, as the accessibility reader gives it.
fn shade_row() -> Value {
    let node = |id: &str, text: &str| {
        object!({
            "rawType": "android.widget.TextView", "identifier": id, "text": text,
            "bounds": { "x": 44, "y": 600, "w": 992, "h": 200 },
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        })
    };
    let mut row = node("expandableNotificationRow", "");
    row["children"] = object!([node("title", TITLE), node("text", "It is on its way")]);
    row
}

/// A notification that leaves the list when it is opened is read back by
/// the app adb says is resumed afterwards, and another app, none, or a
/// read that failed is what the result says.
#[test]
fn an_opened_notification_on_android_is_read_back_by_the_app_in_front() {
    let resumed = |package: &str| {
        format!(
            "echo '    ResumedActivity: ActivityRecord{{27c287f u0 {package}/.Main t12}}'; exit 0"
        )
    };
    let other = "com.example.other";
    let cases = [
        (resumed(APP), Ok(()), Some(object!(APP))),
        (
            resumed(other),
            Err(format!("{other} is resumed, not {APP}")),
            Some(object!(other)),
        ),
        (
            "exit 0".to_string(),
            Err("names no resumed activity".to_string()),
            Some(Value::Null),
        ),
        (OFFLINE.to_string(), Err("device offline".to_string()), None),
    ];
    let mut read = 0;
    for (front, want, front_read) in cases {
        let host = Host::new("notification-android");
        let posted = host.at("posted.txt");
        std::fs::write(
            &posted,
            format!(
                "  Notification List:\n    NotificationRecord(0x01: pkg={APP} user=UserHandle{{0}} id=7)\n      \
                 flags=AUTO_CANCEL\n      key=0|{APP}|7|null|10500\n      notification=\n            \
                 extras={{\n                android.title=String ({TITLE})\n                \
                 android.text=String (It is on its way)\n            }}\n      \
                 mCreationTimeMs=1795471390164\n"
            ),
        )
        .expect("the temp dir is writable");
        let touched = host.at("touched");
        host.adb(&format!(
            "{}\n\
             *dumpsys\\ notification*) if [ -e '{touched}' ]; then echo '  Notification List:'; \
             else cat '{posted}'; fi; exit 0;;\n\
             *dumpsys\\ window*) echo '  mCurrentFocus=Window{{1a2b3c u0 NotificationShade}}'; \
             echo '  isKeyguardShowing=false'; exit 0;;\n\
             *dumpsys\\ power*) echo '  mWakefulness=Awake'; exit 0;;\n\
             *dumpsys\\ activity*) {front};;",
            listed()
        ));
        let (port, asked) = android_runner(&[
            ("/tree", android_screen(object!([shade_row()]))),
            ("/tap-at-norm-coord", ok()),
        ]);
        once_touched(&asked, move || {
            std::fs::write(&touched, b"").expect("the temp dir is writable");
        });
        let port = port.to_string();
        let said = said(
            &host,
            &[
                "sim",
                "notification",
                "tap",
                "--device",
                EMULATOR,
                "--app",
                APP,
                "--title",
                TITLE,
                "--runner-port",
                &port,
            ],
        );
        assert_eq!(said["verb"], "sim notification tap", "{said}");
        assert_eq!(
            said["device"],
            object!({ "id": EMULATOR, "kind": "emulator" }),
            "{said}"
        );
        assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
        read_back(&said, want.as_ref().map(|_| ()).map_err(String::as_str));
        let mut after = object!({ "opened": TITLE });
        if let Some(front) = front_read {
            after["front"] = front;
        }
        if want.is_ok() {
            after["readThrough"] = "adb dumpsys activity".into();
        }
        assert_eq!(said["after"], after, "{said}");
        read += 1;
    }
    assert_eq!(read, 4);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the temp dir is writable");
    for entry in std::fs::read_dir(from).expect("the fixture is there") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy a fixture file");
        }
    }
}

/// The app whose two delivered notifications the stores under
/// `smix-simctl/tests/fixtures/notification-data` hold: `T2` and `T1`.
const DELIVERED_TO: &str = "jp.golia.smix.fixture";
const ITS_STORE: &str = "5216A654-A440-4B81-8F6C-D1BE3EE07E43";

/// A simulator's screen with one banner on it, or none.
fn springboard(banner: Option<(&str, &str)>) -> Answer {
    let node = |raw: &str, id: &str, label: &str| {
        object!({
            "rawType": raw, "identifier": id, "label": label,
            "bounds": { "x": 14, "y": 60, "w": 374, "h": 66 },
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": [],
        })
    };
    let cells: Vec<Value> = banner
        .iter()
        .map(|&(title, body)| {
            let mut cell = node("other", "NotificationShortLookView", "");
            cell["children"] = object!([
                node("staticText", "NotificationTitle", title),
                node("staticText", "TextContent.Primary", body),
            ]);
            cell
        })
        .collect();
    let mut window = node("window", "made-up-window", "");
    window["bounds"] = object!({ "x": 0, "y": 0, "w": 402, "h": 874 });
    window["children"] = cells.into();
    let mut root = node("application", "", "");
    root["bounds"] = window["bounds"].clone();
    root["children"] = object!([window]);
    json(root)
}

/// On a simulator a notification that left the app's delivered list was
/// opened; a banner kept in no list only left the screen, which it does
/// by itself, and the result says that is no evidence.
#[test]
fn an_opened_notification_on_a_simulator_is_read_back_from_the_delivered_list() {
    let host = Host::new("notification-ios");
    host.xcrun(&simulator(&host));
    let data = host
        .machine
        .join("Library/Developer/CoreSimulator/Devices")
        .join(SIMULATOR)
        .join("data");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../smix-simctl/tests/fixtures/notification-data"),
        &data,
    );
    let delivered = data
        .join("Library/UserNotifications")
        .join(ITS_STORE)
        .join("DeliveredNotifications.plist");
    assert!(delivered.is_file(), "the fixture has no {delivered:?}");
    let device = object!({ "id": SIMULATOR, "kind": "simulator" });
    let tap = |title: &str, port: u16| {
        let port = port.to_string();
        said(
            &host,
            &[
                "sim",
                "notification",
                "tap",
                "--device",
                SIMULATOR,
                "--app",
                DELIVERED_TO,
                "--title",
                title,
                "--runner-port",
                &port,
            ],
        )
    };

    // shown as a banner and in no list: it is touched and leaves the screen
    let (port, asked) = runner(
        &[
            ("/tree", springboard(Some(("Kept nowhere", "B")))),
            ("/tree", springboard(None)),
            ("/tap-at-norm-coord", ok()),
        ],
        ok(),
    );
    let banner = tap("Kept nowhere", port);
    assert_eq!(banner["device"], device, "{banner}");
    assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
    read_back(&banner, Err("whether or not it was opened"));
    assert_eq!(
        banner["after"],
        object!({ "bannerOnScreen": false }),
        "{banner}"
    );
    assert!(
        delivered.is_file(),
        "a banner's touch removed {delivered:?}"
    );

    let (port, asked) = runner(
        &[
            ("/tree", springboard(Some(("T2", "B1")))),
            ("/tap-at-norm-coord", ok()),
        ],
        ok(),
    );
    let gone = delivered.clone();
    once_touched(&asked, move || {
        std::fs::remove_file(&gone).expect("the fixture's copy is this test's");
    });
    let opened = tap("T2", port);
    assert_eq!(opened["verb"], "sim notification tap", "{opened}");
    assert_eq!(opened["device"], device, "{opened}");
    assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
    read_back(&opened, Ok(()));
    assert_eq!(
        opened["after"],
        object!({ "opened": "T2", "readThrough": "the app's delivered notifications" }),
        "{opened}"
    );
}

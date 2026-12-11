//! The rows of a failed Android `runner up` where a runner answers: one
//! already answering on the port before the command, or the one it
//! started, whose automation sees no app. A port of the test's own answers
//! as the runner, and the stand-in `adb` says what the device would.
#![cfg(unix)]

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_failed_android_runner_up_says_whose_it_is::{a_current_apk, claimed, up_with};
use super::a_failed_android_runner_up_sentences::{self as sentence, Row, Said, driven};
use super::every_command_answers_in_json::EMULATOR;

/// A port of the test's own that answers as a runner whose `/windows` are
/// `windows`: from the start, or once `started` exists.
pub(super) fn a_runner(windows: &'static str, started: Option<PathBuf>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut sock) = conn else { return };
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            let asked = String::from_utf8_lossy(&scratch[..n]).to_string();
            let line = asked.lines().next().unwrap_or("");
            let (status, body) = if started.as_ref().is_some_and(|p| !p.exists()) {
                (503, r#"{"ok":false}"#.to_string())
            } else if line.contains("/windows") {
                (200, format!(r#"{{"ok":true,"windows":{windows}}}"#))
            } else {
                (200, r#"{"ok":true}"#.to_string())
            };
            let _ = write!(
                sock,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port.to_string()
}

const SYSTEM_UI_ONLY: &str =
    r#"[{"package":"com.android.systemui","type":2,"rootReadable":true,"focused":true}]"#;
const A_DIALOG: &str =
    r#"[{"package":"com.example.dialog","type":2,"rootReadable":true,"focused":true}]"#;
pub(super) const ANOTHER_APP: &str =
    r#"[{"package":"com.example.other","type":1,"rootReadable":true,"focused":true}]"#;

/// What the stand-in adb says of the screen: `power` and `window` are the
/// lines of `dumpsys power` and `dumpsys window`.
pub(super) fn screen(power: &str, window: &str) -> String {
    format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 com.example.app/.Main t1}}';;\n\
         *dumpsys\\ power*) echo '{power}';;\n\
         *dumpsys\\ window\\ windows*) ;;\n\
         *dumpsys\\ window*) echo '{window}';;\n\
         *pidof\\ com.android.systemui*) echo 123;;"
    )
}

/// A bring-up against a runner already answering with `windows`: what it
/// printed, and the port.
fn already_answering(
    tag: &str,
    windows: &'static str,
    arms: &str,
    more: &[&str],
) -> (Output, String) {
    let host = claimed(tag, arms);
    a_current_apk(&host);
    let port = a_runner(windows, None);
    (up_more(&host, &port, more), port)
}

pub(super) fn up_more(host: &Host, port: &str, more: &[&str]) -> Output {
    if more.is_empty() {
        return up_with(host, port, &[]);
    }
    let line = [
        "runner",
        "up",
        "--platform",
        "android",
        "--device",
        super::every_command_answers_in_json::EMULATOR,
        "--runner-port",
        port,
        "--json",
    ];
    super::a_runner_failure_says_whose_it_is::smix_on(host, &[&line[..], more].concat())
        .output()
        .expect("smix runs")
}

/// A bring-up whose runner, once started, sees only system UI, on a
/// screen the stand-in adb describes with `power` and `window`: what it
/// printed, and the port.
fn started_seeing_no_app(tag: &str, power: &str, window: &str) -> (Output, String) {
    let arms = format!(
        "{}\n*am\\ instrument*) echo $$ >> \"$0.pids\"; exec sleep 300;;",
        screen(power, window)
    );
    let host = claimed(tag, &arms);
    a_current_apk(&host);
    let started = host.dir.path().join("sdk/platform-tools/adb.pids");
    let port = a_runner(SYSTEM_UI_ONLY, Some(started));
    (up_with(&host, &port, &[]), port)
}

fn a_dialog_covers_the_app() -> Said {
    let arms = screen("  mWakefulness=Awake", "  isKeyguardShowing=false");
    let (out, port) = already_answering("up-covered", A_DIALOG, &arms, &[]);
    let says = format!(
        "port {port} answers /health, but a window of com.example.dialog holds the focus and no \
         application window can be read behind it (windows: com.example.dialog (an input \
         method window, focused)) — a system dialog or an input method's own screen is in \
         front of the app. smix does not dismiss it: a BACK key would answer it for whoever \
         uses the device. Close it on the device and bring the runner up again."
    );
    Said { out, says }
}

/// How a runner answering and out of place is brought back.
fn in_place(bring: &str) -> String {
    format!(
        "{bring} it back in place:\n  smix runner up --device {EMULATOR} --platform android --force"
    )
}

fn the_runner_sees_another_app() -> Said {
    let arms = screen("  mWakefulness=Awake", "  isKeyguardShowing=false");
    let (out, port) = already_answering("up-behind", ANOTHER_APP, &arms, &[]);
    let says = format!(
        "port {port} answers /health, but the runner does not see the app that is in front. \
         com.example.app is resumed on the device; the runner's windows are com.example.other. \
         Its accessibility connection is behind the device — every tree it serves describes a \
         screen nobody is looking at.\n\n{}",
        in_place("Bring")
    );
    Said { out, says }
}

fn the_app_named_is_not_installed() -> Said {
    // the device resumes the app the runner sees, and the one named is not there
    let arms = format!(
        "*dumpsys\\ activity\\ activities*) echo '  ResumedActivity: ActivityRecord{{1 u0 com.example.other/.Main t1}}';;\n\
         *pm\\ list\\ packages*) ;;\n{}",
        screen("  mWakefulness=Awake", "  isKeyguardShowing=false")
    );
    let (out, _) = already_answering(
        "up-app-missing",
        ANOTHER_APP,
        &arms,
        &["--app", "com.example.app"],
    );
    let says = sentence::not_installed();
    Said { out, says }
}

fn the_lock_screen_over_a_runner_answering() -> Said {
    let arms = screen("  mWakefulness=Awake", "  isKeyguardShowing=true");
    let (out, port) = already_answering("up-unsettled-locked", SYSTEM_UI_ONLY, &arms, &[]);
    let says = format!(
        "port {port} answers /health, but the lock screen is showing: the app is behind it, \
         where the automation cannot read it. The runner is fine. Unlock the device and bring \
         the runner up again:\n  {}\n(what was read: {})",
        sentence::unlock(),
        sentence::only_system_ui()
    );
    Said { out, says }
}

fn only_system_ui_on_a_runner_answering() -> Said {
    let arms = screen("  mWakefulness=Awake", "  isKeyguardShowing=false");
    let (out, port) = already_answering("up-unsettled", SYSTEM_UI_ONLY, &arms, &[]);
    let says = format!(
        "port {port} answers /health, but {}.\n\nIf no lock screen is up, the runner itself is \
         stuck; {}",
        sentence::only_system_ui(),
        in_place("bring")
    );
    Said { out, says }
}

fn on_and_unlocked_and_no_app() -> Said {
    let (out, port) = started_seeing_no_app(
        "up-no-app-awake",
        "  mWakefulness=Awake",
        "  isKeyguardShowing=false",
    );
    let screen = format!(
        "The display is on and unlocked, so this is what a crashed-and-restarted \
         instrumentation looks like — the server is up, `getWindows()` is not. Bring the \
         runner up again:\n  smix runner up --platform android --device {EMULATOR}"
    );
    let says = sentence::no_app(&port, &screen);
    Said { out, says }
}

fn locked_and_no_app() -> Said {
    let (out, port) = started_seeing_no_app(
        "up-no-app-locked",
        "  mWakefulness=Awake",
        "  isKeyguardShowing=true",
    );
    let screen = format!(
        "The lock screen is showing: the app is behind it, where the automation cannot read \
         it. The runner was not at fault. Unlock the device and bring the runner up again:\n  \
         {}",
        sentence::unlock()
    );
    let says = sentence::no_app(&port, &screen);
    Said { out, says }
}

fn off_and_no_app() -> Said {
    let (out, port) = started_seeing_no_app(
        "up-no-app-off",
        "  mWakefulness=Asleep",
        "  isKeyguardShowing=false",
    );
    let screen = format!(
        "The display is off (Asleep): nothing is drawn, so there is no application window to \
         read. The runner was not at fault. Wake the device and bring the runner up again:\n  \
         smix sim wake --device {EMULATOR}\nsmix does not turn a device's screen on by itself."
    );
    let says = sentence::no_app(&port, &screen);
    Said { out, says }
}

const ROWS: [Row; 8] = [
    Row {
        origin: "smix-capsule runner_android/up.rs:judge_running_runner (covered)",
        fails: "a dialog of another package holds the focus in front of the app",
        cause: "device",
        drive: a_dialog_covers_the_app,
    },
    Row {
        origin: "smix-capsule runner_android.rs:runner_view_is_current (another app)",
        fails: "the runner answering sees another app than the one the device resumed",
        cause: "smix",
        drive: the_runner_sees_another_app,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (not installed)",
        fails: "the app named with --app is not installed on the device",
        cause: "flow",
        drive: the_app_named_is_not_installed,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:unsettled_refusal (locked)",
        fails: "a runner answering, and the lock screen over the app",
        cause: "device",
        drive: the_lock_screen_over_a_runner_answering,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:unsettled_refusal (read unlocked)",
        fails: "a runner answering, only system UI readable, the lock screen read as not showing",
        cause: "unknown",
        drive: only_system_ui_on_a_runner_answering,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (awake and unlocked)",
        fails: "the runner started serves no window on a screen on and unlocked",
        cause: "smix",
        drive: on_and_unlocked_and_no_app,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (locked)",
        fails: "the runner started, and the lock screen over the app",
        cause: "device",
        drive: locked_and_no_app,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (display off)",
        fails: "the runner started, and the display is off",
        cause: "device",
        drive: off_and_no_app,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_where_a_runner_answers() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 8);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}

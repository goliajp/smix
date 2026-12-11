//! The rows of a failed Android `runner up` from the step that replaces a
//! runner already answering to the wait for the one it started. Every
//! sentence here is followed by what the bring-up took back, and the
//! failure it is built around decides whose it is.
#![cfg(unix)]

use std::io::{Read, Write};
use std::process::Output;

use super::a_failed_android_runner_up_says_whose_it_is::{
    a_current_apk, an_apk_older_than_its_sources, claimed, up_with,
};
use super::a_failed_android_runner_up_sentences::{self as sentence, Row, Said, driven};
use super::every_command_answers_in_json::EMULATOR;

/// A line the platform writes when another UiAutomation client holds the
/// device's accessibility connection.
const TAKEN: &str = "java.lang.IllegalStateException: UiAutomationService \
                     android.accessibilityservice.IAccessibilityServiceClient$Stub$Proxy@1 \
                     already registered!";
/// The line the activity manager writes when a starting process did not
/// attach in time.
pub(super) const NOT_ATTACHED: &str = "INSTRUMENTATION_RESULT: shortMsg=failed to attach";

/// A stand-in's command that puts a directory where its own log is, so the
/// log cannot be read as a file.
pub(super) fn a_directory_for_the_log() -> String {
    format!("l=.smix/runner/runner-{EMULATOR}.log; rm -f \"$l\" && mkdir \"$l\"")
}

/// What the system says reading a directory as a file.
pub(super) const A_DIRECTORY: &str = "Is a directory (os error 21)";

/// A port of the test's own that answers 200 to every request.
fn a_port_that_answers() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut sock) = conn else { return };
            let mut scratch = [0u8; 2048];
            let _ = sock.read(&mut scratch);
            let body = r#"{"ok":true}"#;
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port.to_string()
}

/// `then`, once the ledger of the test's own machine directory names the
/// runner this stand-in is.
///
/// smix records the host-side `am instrument` right after it starts it, and
/// a stand-in that ends before that is a runner that could not be recorded,
/// which is a row of its own. The ledger is polled, never slept on as a
/// guess; a product that never records it makes the stand-in end with
/// exit status 3 and say so, which no row expects.
fn once_recorded(then: &str) -> String {
    format!(
        "n=0; until grep -q androidRunner \"$SMIX_MACHINE_DIR/leases/{EMULATOR}.json\" 2>/dev/null; do \
         n=$((n+1)); if [ $n -gt 300 ]; then echo 'the ledger never named this runner'; exit 3; fi; \
         sleep 0.1; done; {then}"
    )
}

/// A bring-up whose stand-in `am instrument` runs `instrument`, waiting
/// `seconds` for a runner nobody answers for: what it printed, and the port.
pub(super) fn started(tag: &str, instrument: &str, seconds: &str) -> (Output, String) {
    let host = claimed(tag, &format!("*am\\ instrument*) {instrument};;"));
    a_current_apk(&host);
    let port = super::nobody_listens::nobody_listens();
    let out = up_with(&host, &port, &[("SMIX_RUNNER_UP_TIMEOUT_SECS", seconds)]);
    (out, port.to_string())
}

fn the_runner_answering_is_not_stopped() -> Said {
    let host = claimed(
        "up-replace-not-stopped",
        "*force-stop*) echo 'error: device offline' >&2; exit 1;;",
    );
    // a fresh build makes whatever answers the old runner, to be replaced
    an_apk_older_than_its_sources(
        &host,
        Some(
            "touch \"$(dirname \"$0\")/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk\"; exit 0",
        ),
    );
    let port = a_port_that_answers();
    let says = format!(
        "the runner being replaced was not stopped: {}\nStill on \
         {EMULATOR}: the runner that answered on host port {port} before this command, which \
         installed, forwarded and recorded nothing. `smix runner down --device {EMULATOR}` \
         stops that runner.",
        sentence::not_stopped("dev.smix.runner.test", "error: device offline")
    );
    Said {
        out: up_with(&host, &port, &[]),
        says,
    }
}

fn the_log_directory_cannot_be_made() -> Said {
    let host = claimed("up-no-log-dir", "");
    a_current_apk(&host);
    std::fs::write(host.dir.path().join(".smix/runner"), "a file").expect("a file in the way");
    let port = super::nobody_listens::nobody_listens();
    let dir = host
        .dir
        .path()
        .canonicalize()
        .expect("the temp dir resolves");
    let says = format!(
        "create {:?}: File exists (os error 17){}",
        dir.join(".smix/runner"),
        sentence::taken_back(&port)
    );
    Said {
        out: up_with(&host, &port, &[]),
        says,
    }
}

fn ended_with_another_client() -> Said {
    let (out, port) = started(
        "up-ended-taken",
        &once_recorded(&format!("echo '{TAKEN}'; exit 1")),
        "30",
    );
    let says = sentence::ended(&port, sentence::ANOTHER_CLIENT, TAKEN);
    Said { out, says }
}

fn ended_unattached() -> Said {
    let (out, port) = started(
        "up-ended-attach",
        &once_recorded(&format!("echo '{NOT_ATTACHED}'; exit 1")),
        "30",
    );
    let says = sentence::ended(&port, sentence::NOT_ATTACHED, NOT_ATTACHED);
    Said { out, says }
}

fn ended_saying_nothing_known() -> Said {
    let (out, port) = started(
        "up-ended",
        &once_recorded("echo 'INSTRUMENTATION_FAILED'; exit 1"),
        "30",
    );
    let says = sentence::ended(&port, "", "INSTRUMENTATION_FAILED");
    Said { out, says }
}

fn ended_with_an_unread_log() -> Said {
    let (out, port) = started(
        "up-ended-unread",
        &once_recorded(&format!("{}; exit 1", a_directory_for_the_log())),
        "30",
    );
    let says = sentence::ended(&port, &sentence::log_unread(A_DIRECTORY), "");
    Said { out, says }
}

fn never_answered_with_an_unread_log() -> Said {
    let (out, port) = started(
        "up-timed-out-unread",
        &format!("{}; exec sleep 30", a_directory_for_the_log()),
        "1",
    );
    let says = sentence::not_healthy(&port, &sentence::log_unread(A_DIRECTORY), "");
    Said { out, says }
}

fn never_answered() -> Said {
    let (out, port) = started("up-timed-out", "exec sleep 30", "1");
    let says = sentence::not_healthy(&port, "", "");
    Said { out, says }
}

fn never_answered_with_another_client() -> Said {
    let (out, port) = started(
        "up-timed-out-taken",
        &format!("echo '{TAKEN}'; exec sleep 30"),
        "1",
    );
    let says = sentence::not_healthy(&port, sentence::ANOTHER_CLIENT, TAKEN);
    Said { out, says }
}

fn never_answered_unattached() -> Said {
    let (out, port) = started(
        "up-timed-out-attach",
        &format!("echo '{NOT_ATTACHED}'; exec sleep 30"),
        "1",
    );
    let says = sentence::not_healthy(&port, sentence::NOT_ATTACHED, NOT_ATTACHED);
    Said { out, says }
}

const ROWS: [Row; 10] = [
    Row {
        origin: "smix-capsule runner_android/up.rs:up_with_options (replaced runner, adb exited)",
        fails: "adb ends `am force-stop` of the runner being replaced in failure",
        cause: "unknown",
        drive: the_runner_answering_is_not_stopped,
    },
    Row {
        origin: "smix-capsule runner_android/up.rs:spawn_instrumentation (log directory)",
        fails: "the runner's log directory under the workspace cannot be made",
        cause: "host",
        drive: the_log_directory_cannot_be_made,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (ended, another client)",
        fails: "the instrumentation ended: another UiAutomation client holds the device",
        cause: "host",
        drive: ended_with_another_client,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (ended, not attached)",
        fails: "the instrumentation ended: Android gave up starting its process",
        cause: "device",
        drive: ended_unattached,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (ended, no cause named)",
        fails: "the instrumentation ended and its log names no cause smix knows",
        cause: "unknown",
        drive: ended_saying_nothing_known,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (ended, log unread)",
        fails: "the instrumentation ended and its log could not be read",
        cause: "unknown",
        drive: ended_with_an_unread_log,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (timed out)",
        fails: "no answer in time, and the log names no cause smix knows",
        cause: "unknown",
        drive: never_answered,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, log unread)",
        fails: "no answer in time, and the instrumentation's log could not be read",
        cause: "unknown",
        drive: never_answered_with_an_unread_log,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, another client)",
        fails: "no answer in time, and another UiAutomation client holds the device",
        cause: "host",
        drive: never_answered_with_another_client,
    },
    Row {
        origin: "smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, not attached)",
        fails: "no answer in time, and Android gave up starting the runner's process",
        cause: "device",
        drive: never_answered_unattached,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_once_it_starts_something() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 10);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}

//! The rows of a failed Android `runner up` whose instrumentation was
//! started and not recorded in the device's ledger: it ended first, or the
//! ledger could not be written. Each is followed by what the bring-up took
//! back.
#![cfg(unix)]

use super::a_failed_android_runner_up_says_whose_it_is::{a_current_apk, claimed, up_with};
use super::a_failed_android_runner_up_says_whose_it_is_started::{NOT_ATTACHED, started};
use super::a_failed_android_runner_up_sentences::{self as sentence, Row, Said, driven};
use super::a_json_answer_is_one_object::object;
use super::every_command_answers_in_json::EMULATOR;

/// What the sentence of a runner that ended carries when smix saw it end
/// before it recorded it, and only then.
const EXITED: &str = "\nIts process ended before it could be recorded in the device ledger";

/// A stand-in that writes the line of a process that did not attach and
/// ends at once. smix records the process right after starting it, so the
/// run either finds it gone then (not recorded) or sees it end while it
/// waits for the runner (ended); both read the same log and must say the
/// same cause and the same words about it.
fn ended_at_once_unattached() -> Said {
    let (out, port) = started(
        "up-exited-attach",
        &format!("echo '{NOT_ATTACHED}'; exit 1"),
        "30",
    );
    let ended = sentence::ended(&port, sentence::NOT_ATTACHED, NOT_ATTACHED);
    let taken_back = sentence::taken_back(&port);
    let exited = format!(
        "{}{EXITED}{taken_back}",
        ended
            .strip_suffix(&taken_back)
            .expect("ended with what was taken back")
    );
    let why = object(&out, "runner up")["why"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let says = if why == exited {
        eprintln!("ended at once: smix found the process gone before it recorded it");
        exited
    } else {
        eprintln!("ended at once: smix recorded the process and then saw it end");
        ended
    };
    Said { out, says }
}

/// The ledger file of the emulator becomes a directory as the last adb
/// call before the instrumentation is started, so the read before the
/// write of its row fails; the stand-in runner keeps running until smix
/// stops it.
fn the_ledger_is_not_written() -> Said {
    let ledger = format!("\"$SMIX_MACHINE_DIR/leases/{EMULATOR}.json\"");
    let host = claimed(
        "up-ledger-unwritable",
        &format!(
            "*forward\\ tcp*) rm -f {ledger} && mkdir {ledger}; exit $?;;\n\
             *am\\ instrument*) exec sleep 30;;"
        ),
    );
    a_current_apk(&host);
    let port = super::nobody_listens::nobody_listens();
    let out = up_with(&host, &port, &[]);
    let path = host.machine.join(format!("leases/{EMULATOR}.json"));
    let failed = format!(
        "lease I/O failed at {}: Is a directory (os error 21)",
        path.display()
    );
    // the pid is the stand-in's, which only the run knows; every other
    // word of the sentence is compared whole
    let why = object(&out, "runner up")["why"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let pid: String = why
        .split_once(&format!("{failed}; pid "))
        .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
        .unwrap_or_default();
    let says = format!(
        "the runner could not be recorded in the device ledger: {failed}; pid {pid} was stopped \
         rather than left unrecorded{}\nThe ledger row for {EMULATOR} was not dropped: {failed}",
        sentence::taken_back(&port.to_string())
    );
    Said { out, says }
}

const ROWS: [Row; 2] = [
    Row {
        origin: "smix-capsule runner_android/instrumentation.rs:record_or_abandon (exited, not attached)",
        fails: "the instrumentation ended at once: Android gave up starting its process",
        cause: "device",
        drive: ended_at_once_unattached,
    },
    Row {
        origin: "smix-capsule runner_android/instrumentation.rs:record_or_abandon (ledger not written)",
        fails: "the device ledger of this machine cannot be written",
        cause: "host",
        drive: the_ledger_is_not_written,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_when_its_runner_is_not_recorded() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 2);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}

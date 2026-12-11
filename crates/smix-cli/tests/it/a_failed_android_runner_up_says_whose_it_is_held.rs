//! The rows of a failed Android `runner up` refused because the emulator
//! is not this command's to drive: nobody claimed it, its ledger does not
//! read, or another live process holds it.
#![cfg(unix)]

use std::process::{Command, Output};
use std::time::{Duration, Instant};

use super::a_device_change_is_read_back::listed;
use super::a_failed_android_runner_up_says_whose_it_is::{claimed, driven, up_with};
use super::a_runner_failure_says_whose_it_is::{Row, host, leases};
use super::every_command_answers_in_json::EMULATOR;

fn up(host: &super::a_device_change_is_read_back::Host) -> Output {
    let port = super::nobody_listens::nobody_listens();
    up_with(host, &port, &[])
}

fn an_emulator_nobody_claimed() -> Output {
    let host = host("up-unclaimed");
    host.adb(&listed());
    up(&host)
}

fn an_emulator_whose_ledger_does_not_read() -> Output {
    let host = host("up-ledger-unread");
    host.adb(&listed());
    let ledger = leases(&host).path().join(format!("{EMULATOR}.json"));
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers' place");
    std::fs::write(ledger, "{ not a ledger").expect("write");
    up(&host)
}

/// A claimed emulator whose ledger names a live `sleep` of this test as its
/// holder; the `sleep` is ended once the command has answered.
fn another_live_process_holds_it() -> Output {
    let host = claimed("up-held", "");
    let mut holder = Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("sleep runs");
    let until = Instant::now() + Duration::from_secs(10);
    let held_by = loop {
        let read = smix_lease::holder::identify_checked(holder.id())
            .expect("the process table answers")
            .expect("the child is running");
        if read.cmd == "sleep 300" {
            break read;
        }
        assert!(
            Instant::now() < until,
            "the child never showed its command line: {read:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    smix_lease::store::set_holder(&leases(&host), EMULATOR, held_by).expect("writable");
    let out = up(&host);
    holder.kill().expect("the sleep is ended");
    holder.wait().expect("the sleep is reaped");
    out
}

const ROWS: [Row; 3] = [
    Row {
        origin: "smix-capsule device_fence.rs:refused (Unanswered)",
        fails: "an emulator nothing of smix booted and nobody claimed",
        cause: "flow",
        says: "was not started by smix and nobody has claimed it",
        drive: an_emulator_nobody_claimed,
    },
    Row {
        origin: "smix-capsule device_fence.rs:refused (LedgerUnread)",
        fails: "the emulator's ledger on this machine does not parse",
        cause: "host",
        says: "the device ledger could not be read",
        drive: an_emulator_whose_ledger_does_not_read,
    },
    Row {
        origin: "smix-capsule holder_gate.rs:android_gate (Foreign)",
        fails: "another live process of this machine holds the emulator",
        cause: "host",
        says: "emulator-5998 is being driven by another process, so `runner up` would end a run that is not ours",
        drive: another_live_process_holds_it,
    },
];

#[test]
fn a_failed_android_runner_up_says_whose_failure_it_is_where_the_emulator_is_not_its_to_drive() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 3);
}

/// The place and cause of each row, for the list of every place.
pub(super) fn origins() -> Vec<(&'static str, &'static str)> {
    ROWS.iter().map(|r| (r.origin, r.cause)).collect()
}

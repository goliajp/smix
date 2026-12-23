//! A capsule command that fails with a sentence says whose failure it is.
//! A row is one place a sentence is built; every row is driven through the
//! real binary on a machine directory of its own, with no device.

use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_runner_failure_says_whose_it_is::{
    PHONE, Row, SIMULATOR, driven, host, registered, run, with_a_simulator,
};
use smix_simctl::registry::DeviceKind;

fn with_a_phone(tag: &str) -> Host {
    let host = host(tag);
    registered(&host, "phone", PHONE, DeviceKind::PhysicalIos, None);
    host
}

fn up_on_a_phone() -> Output {
    let line = ["capsule", "up", "--device", "phone", "--app", "a.b"];
    let host = with_a_phone("capsule-up-phone");
    run(
        &host,
        &[&line[..], &["--runner-port", "22971", "--json"]].concat(),
    )
}

pub(super) fn down(host: &Host, device: &str) -> Output {
    run(host, &["capsule", "down", "--device", device, "--json"])
}

fn down_on_a_phone() -> Output {
    down(&with_a_phone("capsule-down-phone"), "phone")
}

/// Where an smix before the store kept the simulator's capsule.
fn old_file(host: &Host) -> std::path::PathBuf {
    let capsules = host.dir.path().join(".smix").join("capsule");
    std::fs::create_dir_all(&capsules).expect("the old records' place");
    capsules.join(format!("{SIMULATOR}.state.json"))
}

fn down_with_an_old_record_that_does_not_parse() -> Output {
    let host = with_a_simulator("capsule-down-old-damaged");
    std::fs::write(old_file(&host), "{not a capsule").expect("write");
    down(&host, "sim-a")
}

fn down_with_an_old_record_that_does_not_read() -> Output {
    let host = with_a_simulator("capsule-down-old-unread");
    std::fs::create_dir(old_file(&host)).expect("a directory where the file was");
    down(&host, "sim-a")
}

/// Put `record` where this machine keeps the simulator's capsule.
pub(super) fn with_a_capsule_recorded(tag: &str, record: &[u8]) -> Host {
    let host = with_a_simulator(tag);
    let records = host.machine.join("capsules");
    std::fs::create_dir_all(&records).expect("the records' directory");
    std::fs::write(records.join(format!("{SIMULATOR}.json")), record).expect("write");
    host
}

/// A capsule on a port nothing listens on, whose capture is at `endpoint`.
pub(super) fn a_capsule_capturing_at(port: u16, endpoint: &str) -> String {
    // a process that runs stands for the simulator this capsule turned on
    let booted = serde_json::to_string(&smix_lease::store::identify_self()).expect("JSON");
    format!(
        "{{\"mode\":\"hard\",\"udid\":\"{SIMULATOR}\",\"started_at\":\"2026-12-11T00:00:00Z\",\
         \"runner_port\":{port},\"capture_endpoint\":\"{endpoint}\",\
         \"window_was_on_screen\":false,\"no_capture\":false,\"booted\":{booted}}}"
    )
}

fn down_with_a_record_that_does_not_read() -> Output {
    let host = with_a_capsule_recorded("capsule-down-damaged", b"{not a capsule");
    down(&host, "sim-a")
}

fn down_with_a_capture_endpoint_that_is_no_http_address() -> Output {
    let record = a_capsule_capturing_at(22972, "ftp://made-up");
    let host = with_a_capsule_recorded("capsule-down-scheme", record.as_bytes());
    down(&host, "sim-a")
}

fn down_with_no_capture_server() -> Output {
    let record = a_capsule_capturing_at(22973, "http://127.0.0.1:1");
    let host = with_a_capsule_recorded("capsule-down-no-server", record.as_bytes());
    down(&host, "sim-a")
}

const ROWS: [Row; 7] = [
    Row {
        origin: "cmd/capsule.rs:capsule (up on a phone)",
        fails: "the caller asks for a capsule on a device that is no simulator",
        cause: "flow",
        says: "phone cannot do this: a capsule begins by booting the device",
        drive: up_on_a_phone,
    },
    Row {
        origin: "cmd/capsule.rs:capsule (down on a phone)",
        fails: "the caller takes a capsule down on a device that is no simulator",
        cause: "flow",
        says: "phone cannot do this: a capsule is brought up on a simulator alone",
        drive: down_on_a_phone,
    },
    Row {
        origin: "capsule/state.rs:old_record (DecodeLegacy)",
        fails: "a capsule file of this machine an earlier smix wrote does not parse",
        cause: "host",
        says: "deserialize ",
        drive: down_with_an_old_record_that_does_not_parse,
    },
    Row {
        origin: "capsule/state.rs:old_record (ReadLegacy)",
        fails: "a capsule file of this machine an earlier smix wrote does not read",
        cause: "host",
        says: "read ",
        drive: down_with_an_old_record_that_does_not_read,
    },
    Row {
        origin: "capsule/state.rs:Records::read (File)",
        fails: "this machine's record of the capsule does not read",
        cause: "host",
        says: "read capsule 00000000-0000-4000-8000-0000000C12A0: ",
        drive: down_with_a_record_that_does_not_read,
    },
    Row {
        origin: "capsule/capture_http.rs:parse_url (Scheme)",
        fails: "the capture endpoint the capsule was brought up with is no http address",
        cause: "flow",
        says: "its record is kept: capture: only http:// supported, got ftp://made-up",
        drive: down_with_a_capture_endpoint_that_is_no_http_address,
    },
    Row {
        origin: "capsule/capture_http.rs:post_json (connect)",
        fails: "nothing on this machine takes a connection at the capture endpoint",
        cause: "host",
        says: "its record is kept: capture: connect 127.0.0.1:1: ",
        drive: down_with_no_capture_server,
    },
];

#[test]
fn a_failed_capsule_command_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 7);
}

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

fn down(host: &Host, device: &str) -> Output {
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

const ROWS: [Row; 4] = [
    Row {
        origin: "capsule.rs:capsule_supports (up)",
        fails: "the caller asks for a capsule on a device that is no simulator",
        cause: "flow",
        says: "capsule up is for iOS Simulators, and phone is a physical iPhone or iPad",
        drive: up_on_a_phone,
    },
    Row {
        origin: "capsule.rs:capsule_supports (down)",
        fails: "the caller takes a capsule down on a device that is no simulator",
        cause: "flow",
        says: "capsule up is for iOS Simulators, and phone is a physical iPhone or iPad",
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
];

#[test]
fn a_failed_capsule_command_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 4);
}

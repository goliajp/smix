//! `smix runner cycle` on a phone with no record of how its runner was
//! signed, or with one that cannot be read, stops before it stops
//! anything.
//!
//! A hard cycle tore the runner and its forward down and then built a
//! runner for a simulator destination with the phone's id. The ledger
//! here is written into a machine directory of the test's own, around
//! processes that have ended; nothing answers on the port, so the cycle
//! falls to the hard one, and no device is asked anything.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;

const PHONE: &str = "00008999-000A11C0FFEE005E";

/// A runner and its forward recorded for the phone around processes that
/// have ended, then a hard cycle asked for: what it said and how it ended.
fn a_cycle_of_a_recorded_phone_runner(
    tag: &str,
    before: impl Fn(&std::path::Path),
) -> (super::scratch::Scratch, LeaseDir, std::process::Output) {
    let (m, port) = a_workspace(tag);
    let leases = LeaseDir::at(m.join("leases"));
    let add = |row| smix_lease::store::add_resource(&leases, PHONE, row).expect("record a row");
    add(Resource::Runner {
        port,
        proc: a_process_that_has_ended(),
        bundle: Some("dev.fixture".into()),
        log: None,
    });
    add(Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: a_process_that_has_ended(),
    });

    let port_text = port.to_string();
    let mut c = smix(&m, &["runner", "cycle", "--runner-port", &port_text]);
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    before(&m);
    let out = c.output().expect("smix runs");
    (m, leases, out)
}

fn rows_left(leases: &LeaseDir) -> Vec<&'static str> {
    smix_lease::store::read(leases, PHONE)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .map(|r| match r {
            Resource::Runner { .. } => "runner",
            Resource::PortForward { .. } => "forward",
            _ => "another row",
        })
        .collect()
}

#[test]
fn a_phone_s_runner_nobody_said_how_to_sign_is_not_torn_down_to_be_rebuilt() {
    let (_m, leases, out) = a_cycle_of_a_recorded_phone_runner("cycle-phone-unsaid", |_| {});
    let said = text(&out);

    assert_eq!(out.status.code(), Some(1), "{said}");
    for part in [
        "does not say which team signed it".to_string(),
        "Nothing was stopped".to_string(),
        format!("smix runner down --device {PHONE}"),
        format!("smix runner up --device {PHONE} --team <TEAM>"),
    ] {
        assert!(said.contains(&part), "{part:?} is missing:\n{said}");
    }
    assert_eq!(
        rows_left(&leases),
        ["runner", "forward"],
        "the rows went with a refusal:\n{said}"
    );
}

/// A record that is there and does not parse is not a phone with none:
/// the file is named, and nothing is stopped for a build signed by a guess.
#[test]
fn a_record_of_the_build_that_does_not_parse_is_named_and_nothing_is_torn_down() {
    let (m, leases, out) = a_cycle_of_a_recorded_phone_runner("cycle-phone-broken", |m| {
        std::fs::create_dir(m.join("runner-builds")).expect("the machine directory is writable");
        std::fs::write(
            m.join("runner-builds").join(format!("{PHONE}.json")),
            "{not json",
        )
        .expect("a broken record");
    });
    let said = text(&out);
    let file = m.join("runner-builds").join(format!("{PHONE}.json"));

    assert_eq!(out.status.code(), Some(1), "{said}");
    for part in [
        file.display().to_string(),
        "does not read as the record of how the runner on".to_string(),
        format!("smix runner down --device {PHONE}"),
        format!("smix runner up --device {PHONE} --team <TEAM>"),
    ] {
        assert!(said.contains(&part), "{part:?} is missing:\n{said}");
    }
    assert!(
        !said.contains("does not say which team signed it"),
        "a record that cannot be read was taken for none:\n{said}"
    );
    assert_eq!(
        rows_left(&leases),
        ["runner", "forward"],
        "the rows went with a refusal:\n{said}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("the record file"),
        "{not json",
        "a refusal rewrote the record it could not read"
    );
}

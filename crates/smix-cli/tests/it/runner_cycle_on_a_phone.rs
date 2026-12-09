//! `smix runner cycle` on a phone whose ledger does not say how its
//! runner was signed stops before it stops anything.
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

#[test]
fn a_phone_s_runner_nobody_said_how_to_sign_is_not_torn_down_to_be_rebuilt() {
    let (m, port) = a_workspace("cycle-phone-unsaid");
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
    let out = c.output().expect("smix runs");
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
    let left: Vec<&str> = smix_lease::store::read(&leases, PHONE)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .map(|r| match r {
            Resource::Runner { .. } => "runner",
            Resource::PortForward { .. } => "forward",
            _ => "another row",
        })
        .collect();
    assert_eq!(
        left,
        ["runner", "forward"],
        "the rows went with a refusal:\n{said}"
    );
}

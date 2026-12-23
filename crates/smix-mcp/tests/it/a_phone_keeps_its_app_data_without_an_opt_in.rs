//! `smix_clear_app_data` over stdio on a registered phone (physical-android):
//! refused with nothing sent while the phone is not opted in, sent once it is,
//! and refused again once that is taken back. The only adb writes down what it
//! was asked and fails, so no phone is reached.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_registered_phone::{PHONE, bound_to};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, record_boot, set_holder};
use smix_simctl::registry::SimRegistry;
use std::path::Path;

const APP: &str = "com.example.app";

/// The error of clearing the app's data.
fn clear(server: &mut Server, id: u32) -> String {
    let (reply, _) = tool(server, id, "smix_clear_app_data", json!({"bundleId": APP}));
    let said = reply["error"]["message"].as_str();
    said.unwrap_or_else(|| panic!("cleared: {reply}")).into()
}

/// The lines adb was asked that name the app.
fn sent(machine: &Path) -> Vec<String> {
    std::fs::read_to_string(machine.join("asked"))
        .expect("the record")
        .lines()
        .filter(|line| line.contains(APP))
        .map(String::from)
        .collect()
}

fn refused(said: &str) {
    let command = said.find(&format!("smix sim allow-destructive --device {PHONE}"));
    assert!(
        command.is_some(),
        "the refusal does not name allow-destructive: {said}"
    );
    let owner = said.find(&format!("the person who owns {PHONE} to decide"));
    assert!(
        owner.is_some() && owner < command,
        "whose decision it is does not come first: {said}"
    );
    assert!(said.contains("clearing the app's data"), "{said}");
}

#[test]
fn a_phone_not_opted_in_is_sent_nothing_and_an_opt_in_counts_until_it_is_taken_back() {
    let (mut server, machine) = bound_to("mcp-phone");
    let registry = machine.path().join("devices");
    refused(&clear(&mut server, 2));
    assert_eq!(sent(machine.path()), Vec::<String>::new());

    SimRegistry::allow_destructive_by_id(&registry, PHONE).expect("opted in");
    let said = clear(&mut server, 3);
    assert!(!said.contains("allow-destructive"), "{said}");
    let after = sent(machine.path());
    assert!(
        after.iter().any(|line| line.contains("pm clear")),
        "opted in, and the phone was sent {after:?}: {said}"
    );

    SimRegistry::revoke_destructive_by_id(&registry, PHONE).expect("taken back");
    refused(&clear(&mut server, 4));
    assert_eq!(sent(machine.path()), after);
}

#[test]
fn a_device_somebody_holds_is_not_cleared() {
    const SERIAL: &str = "emulator-6600";
    let (mut server, machine) = bound_to(SERIAL);
    let leases = LeaseDir::at(machine.path().join("leases"));
    let session = StandIn::called("other-session", machine.path());
    record_boot(&leases, SERIAL, true).expect("record the boot");
    set_holder(&leases, SERIAL, session.proc.clone()).expect("record the holder");
    let said = clear(&mut server, 2);
    assert!(said.contains(&session.proc.pid.to_string()), "{said}");
    assert_eq!(sent(machine.path()), Vec::<String>::new());
    assert!(session.runs());
}

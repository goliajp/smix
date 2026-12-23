//! `smix lease clear` takes away a row of a device no other command
//! reaches, and never one that still describes something running. The
//! phone here has a made-up serial and is registered nowhere; every ledger
//! is in a machine directory of the test's own.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::{a_process_that_has_ended, result_with, verified};
use super::runner_down_two_live_rows::StandIn;
use serde_json::Value;
use smix_lease::store::{LeaseDir, add_resource, record_boot, record_claim, set_holder};
use smix_lease::{ProcIdentity, Resource};
use std::path::PathBuf;

const PHONE: &str = "R5CT0000FAKE";

fn leases(host: &Host) -> LeaseDir {
    LeaseDir::at(host.machine.join("leases"))
}

fn file(host: &Host, id: &str) -> PathBuf {
    host.machine.join("leases").join(format!("{id}.json"))
}

fn runner(proc: &ProcIdentity) -> Resource {
    Resource::Runner {
        port: 22190,
        proc: proc.clone(),
        bundle: None,
        log: None,
    }
}

/// `lease clear` on `id` refused with `code`, its ledger as it was.
fn refused(host: &Host, id: &str, code: i32) -> String {
    let before = std::fs::read(file(host, id)).expect("a ledger");
    let out = host.run(&["lease", "clear", "--device", id]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(code), "{said}");
    assert_eq!(std::fs::read(file(host, id)).expect("kept"), before);
    said
}

fn cleared(host: &Host, id: &str) -> Value {
    let args = ["lease", "clear", "--device", id];
    let said = result_with(host.command(&args), "lease clear", &["removed", "setAside"]);
    verified(&said);
    assert!(!file(host, id).exists(), "{said}");
    assert_eq!(said["after"]["id"], id, "{said}");
    // nothing says what kind of device an unregistered serial is
    assert_eq!(said["device"].is_null(), id == PHONE, "{said}");
    said
}

#[test]
fn a_row_goes_once_nothing_it_names_runs() {
    let host = Host::new("clear-row");
    let leases = leases(&host);
    let mut parts = 0;

    let holder = StandIn::called("clear-holder", host.dir.path());
    record_claim(&leases, PHONE, "a test").expect("a ledger");
    set_holder(&leases, PHONE, holder.proc.clone()).expect("a holder");
    let said = refused(&host, PHONE, 7);
    assert!(said.contains(&format!("pid {}", holder.proc.pid)), "{said}");
    assert!(said.contains("smix lease status --device"), "{said}");
    drop(holder);
    parts += 1;

    let serving = StandIn::called("clear-runner", host.dir.path());
    add_resource(&leases, PHONE, runner(&serving.proc)).expect("a runner");
    set_holder(&leases, PHONE, a_process_that_has_ended()).expect("an ended holder");
    let said = refused(&host, PHONE, 7);
    for part in [
        "the runner on port 22190",
        &format!("pid {}, is still running", serving.proc.pid),
        "is not registered",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("smix runner down"), "{said}");
    assert!(serving.runs(), "a refusal ends nothing");
    drop(serving);
    parts += 1;

    let before: Value =
        serde_json::from_slice(&std::fs::read(file(&host, PHONE)).expect("a ledger"))
            .expect("JSON");
    assert_eq!(cleared(&host, PHONE)["removed"], before);
    parts += 1;

    let out = host.run(&["lease", "clear", "--device", PHONE]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("nothing is recorded"), "{}", text(&out));
    parts += 1;

    std::fs::write(file(&host, PHONE), b"{ torn").expect("a torn ledger");
    let said = cleared(&host, PHONE);
    let kept: Vec<PathBuf> = std::fs::read_dir(host.machine.join("leases"))
        .expect("the ledgers")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.display().to_string().contains(".json.malformed-"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0]).expect("kept"), b"{ torn");
    assert_eq!(said["setAside"], kept[0].display().to_string(), "{said}");
    parts += 1;

    record_claim(&leases, PHONE, "a test").expect("a ledger");
    set_holder(&leases, PHONE, a_process_that_has_ended()).expect("an ended holder");
    for args in [
        &["lease", "scope", "qa", "--device", PHONE][..],
        &["lease", "acquire", "--scope", "qa", "--holder", "somebody"],
    ] {
        let out = host.run(args);
        assert!(out.status.success(), "{}", text(&out));
    }
    let said = refused(&host, PHONE, 7);
    assert!(said.contains("somebody"), "{said}");
    parts += 1;
    assert_eq!(parts, 6);
}

/// A simulator is reached by smix, so the refusal says what ends the runner;
/// and a boot row stays for as long as the simulator is on.
#[test]
fn a_simulator_s_row_says_what_ends_it() {
    let host = Host::new("clear-simulator");
    host.xcrun(&simulator(&host));
    let leases = leases(&host);
    record_boot(&leases, SIMULATOR, true).expect("a boot");
    let serving = StandIn::called("clear-sim-runner", host.dir.path());
    add_resource(&leases, SIMULATOR, runner(&serving.proc)).expect("a runner");
    set_holder(&leases, SIMULATOR, a_process_that_has_ended()).expect("an ended holder");
    let said = refused(&host, SIMULATOR, 7);
    let command = format!("smix runner down --device {SIMULATOR}");
    assert!(said.contains(&command), "{said}");
    drop(serving);

    std::fs::write(host.at("on"), "").expect("switched on");
    let said = refused(&host, SIMULATOR, 1);
    let command = format!("smix sim shutdown --device {SIMULATOR}");
    assert!(said.contains(&command), "{said}");

    // a boot of nobody's, and a setting a run did not put back
    smix_lease::store::remove(&leases, SIMULATOR).expect("the boot");
    let changes = vec![smix_lease::environment::EnvChange {
        setting: "appearance".into(),
        before: "light".into(),
        app: None,
    }];
    add_resource(&leases, SIMULATOR, Resource::Environment { changes }).expect("a setting");
    set_holder(&leases, SIMULATOR, a_process_that_has_ended()).expect("an ended holder");
    let said = refused(&host, SIMULATOR, 1);
    let command = format!("smix lease reconcile --device {SIMULATOR}");
    assert!(said.contains(&command), "{said}");

    std::fs::remove_file(host.at("on")).expect("switched off");
    host.xcrun("*) echo 'simctl is not itself' >&2; exit 3;;");
    let said = refused(&host, SIMULATOR, 1);
    assert!(said.contains("nothing was cleared"), "{said}");
    host.xcrun(&simulator(&host));
    cleared(&host, SIMULATOR);
}

/// A row a newer smix wrote is not one this one may call finished.
#[test]
fn a_row_of_a_kind_this_smix_does_not_know_is_asked_about_too() {
    let host = Host::new("clear-unnamed");
    let leases = leases(&host);
    let serving = StandIn::called("clear-unnamed-row", host.dir.path());
    record_claim(&leases, PHONE, "a test").expect("a ledger");
    set_holder(&leases, PHONE, a_process_that_has_ended()).expect("an ended holder");
    let mut ledger: Value =
        serde_json::from_slice(&std::fs::read(file(&host, PHONE)).expect("a ledger"))
            .expect("JSON");
    ledger["resources"] = serde_json::json!([{ "kind": "later", "proc": serving.proc }]);
    std::fs::write(file(&host, PHONE), ledger.to_string()).expect("write");
    let said = refused(&host, PHONE, 7);
    assert!(said.contains("the process of its `later` row"), "{said}");
    drop(serving);
    let mut newer = ledger.clone();
    newer["resources"][0]["proc"] = serde_json::json!({ "handle": "0x2f" });
    std::fs::write(file(&host, PHONE), newer.to_string()).expect("write");
    let said = refused(&host, PHONE, 1);
    assert!(said.contains("could not be read"), "{said}");
    std::fs::write(file(&host, PHONE), ledger.to_string()).expect("write");
    assert_eq!(cleared(&host, PHONE)["removed"], ledger);
}

#[test]
fn nothing_gets_past_the_refusal() {
    let host = Host::new("clear-help");
    let help = text(&host.run(&["lease", "clear", "--help"]));
    assert!(help.contains("--device"), "{help}");
    assert!(!help.contains("force"), "{help}");
}

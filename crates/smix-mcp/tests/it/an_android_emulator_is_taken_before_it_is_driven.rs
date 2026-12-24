//! `SMIX_UDID` binds an Android device and asks nothing. The first tool that
//! drives it asks what `smix_use` asks, whether smix answers for the device and
//! who holds it, and takes its lease; a refusal is that tool's error, and the
//! next call asks again.

use super::a_fill_that_reads_other_text_is_an_error::{BUNDLE, UDID, tool, unlaunched};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::bound_runner::screen;
use super::plain_runner::{Answer, Asked, runner};
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, add_resource, read, record_boot, set_holder};
use tempfile::TempDir;

const SERIAL: &str = "emulator-6600";

fn bound() -> (Server, Asked, TempDir, LeaseDir) {
    let (port, asked) = runner(
        &[("/tree", screen(&["go"]))],
        Answer::new("404 Not Found", ""),
    );
    let machine = tempfile::tempdir().expect("test machine directory");
    let leases = LeaseDir::at(machine.path().join("leases"));
    let home = machine.path().display().to_string();
    let server = Server::start_with(&[
        ("HOME", home.clone()),
        ("SMIX_MACHINE_DIR", home),
        ("SMIX_RUNNER_PORT", port.to_string()),
        ("SMIX_UDID", SERIAL.into()),
    ])
    .shaken();
    (server, asked, machine, leases)
}

#[test]
fn an_emulator_nobody_answers_for_is_refused_until_smix_has_a_record_of_it() {
    let (mut server, asked, machine, leases) = bound();
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains("was not started by smix and nobody has claimed it"),
        "{reply}"
    );
    assert_eq!(asked.methods(), Vec::<String>::new());

    record_boot(&leases, SERIAL, true).expect("record the boot");
    // as `smix runner up` leaves it: a runner, and nobody holding it
    let host_side = StandIn::called("adb-shell", machine.path());
    let runner = smix_lease::Resource::AndroidRunner {
        port: 6603,
        serial: SERIAL.into(),
        proc: host_side.proc.clone(),
        bundle: None,
    };
    add_resource(&leases, SERIAL, runner).expect("record the runner");
    let exited = StandIn::called("runner-up", machine.path());
    set_holder(&leases, SERIAL, exited.proc.clone()).expect("record the holder");
    drop(exited);
    let (reply, _) = tool(&mut server, 3, "smix_tree", json!({}));
    assert!(reply["result"].is_object(), "{reply}");
    let methods = asked.methods();
    assert!(methods.iter().any(|m| m == "GET /tree"), "{methods:?}");
    let lease = read(&leases, SERIAL).expect("reads").expect("a ledger");
    assert_eq!(lease.holder.pid, server.pid(), "{:?}", lease.holder);
}

#[test]
fn an_emulator_somebody_holds_is_refused_until_they_have_gone() {
    let (mut server, asked, machine, leases) = bound();
    let holder = StandIn::called("somebody", machine.path());
    record_boot(&leases, SERIAL, true).expect("record the boot");
    set_holder(&leases, SERIAL, holder.proc.clone()).expect("record the holder");
    let mut refused = 0;
    for (id, name) in [(2, "smix_tree"), (3, "smix_describe")] {
        let (reply, _) = tool(&mut server, id, name, json!({}));
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains(&holder.proc.pid.to_string()), "{reply}");
        refused += 1;
    }
    assert_eq!(refused, 2);
    assert_eq!(asked.methods(), Vec::<String>::new());

    drop(holder);
    let (reply, _) = tool(&mut server, 4, "smix_tree", json!({}));
    assert!(reply["result"].is_object(), "{reply}");
}

/// The session still remembers holding the device: who holds it is read from
/// the ledger before every tool.
#[test]
fn an_emulator_given_to_another_session_is_refused_to_the_first() {
    let (mut server, asked, machine, leases) = bound();
    record_boot(&leases, SERIAL, true).expect("record the boot");
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    assert!(reply["result"].is_object(), "{reply}");
    let before = asked.methods();

    let session = StandIn::called("took-it-over", machine.path());
    set_holder(&leases, SERIAL, session.proc.clone()).expect("record the holder");
    let mut refused = 0;
    for (id, name, arguments) in [
        (3, "smix_tap", json!({"id": "go"})),
        (4, "smix_tree", json!({})),
    ] {
        let (reply, _) = tool(&mut server, id, name, arguments);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains(&session.proc.pid.to_string()), "{reply}");
        refused += 1;
    }
    assert_eq!(refused, 2);
    assert_eq!(asked.methods(), before, "sent into the other session's run");
}

#[test]
fn a_simulator_bound_at_startup_is_not_asked_who_holds_it() {
    let (mut server, _asked, machine) = unlaunched(vec![], true, true);
    let leases = LeaseDir::at(machine.path().join("leases"));
    let holder = StandIn::called("somebody", machine.path());
    record_boot(&leases, UDID, true).expect("record the boot");
    set_holder(&leases, UDID, holder.proc.clone()).expect("record the holder");
    let launch = json!({"bundleId": BUNDLE});
    let (reply, _) = tool(&mut server, 9, "smix_launch_app", launch);
    assert!(reply["result"].is_object(), "{reply}");
    let lease = read(&leases, UDID).expect("reads").expect("a ledger");
    assert_eq!(lease.holder.pid, holder.proc.pid, "{:?}", lease.holder);
}

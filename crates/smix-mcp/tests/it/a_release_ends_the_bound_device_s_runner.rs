//! `smix_release` gives back the device the session is bound to. It ended
//! the runner on the bound port, whichever device that had become by then,
//! and kept the lease when the ledgers recorded two runners there.
//!
//! The ledgers are in a machine directory of the test's own, and the
//! runners in them are scripts the test starts.

use super::a_fill_that_reads_other_text_is_an_error::{result, tool};
use super::an_android_device_of_another_session_is_not_taken as another;
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, add_resource, read};
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const BOUND: &str = "00000000-0000-4000-8000-0000000006A1";
const OTHER: &str = "00000000-0000-4000-8000-0000000006A2";

pub(super) struct StandIn {
    child: Child,
    pub(super) proc: ProcIdentity,
}

impl StandIn {
    pub(super) fn called(name: &str, dir: &Path) -> Self {
        let script = dir.join(name);
        std::fs::write(
            &script,
            "trap 'exit 0' INT TERM\nwhile :; do sleep 0.05; done\n",
        )
        .expect("the disposable directory is writable");
        let child = Command::new("/bin/sh")
            .arg(&script)
            .spawn()
            .expect("start the stand-in");
        // between fork and exec the child's command line is still this test's
        let started = Instant::now();
        let proc = loop {
            let id = smix_lease::holder::identify_checked(child.id())
                .expect("the table answers")
                .expect("identify the stand-in");
            if id.cmd.contains(name) || started.elapsed() > Duration::from_secs(10) {
                break id;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(proc.cmd.contains(name), "{proc:?}");
        StandIn { child, proc }
    }

    pub(super) fn runs(&self) -> bool {
        smix_lease::holder::probe_checked(&self.proc)
            .expect("the table answers")
            .identity_matches
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `smix_release` on a session bound to [`BOUND`] on a port the ledgers
/// record `devices` on: what it answered, and the runners left running.
fn released(devices: &[&str]) -> (serde_json::Value, Vec<bool>, Vec<bool>) {
    let machine = tempfile::tempdir().expect("test machine directory");
    let leases = LeaseDir::at(machine.path().join("leases"));
    let port = super::bound_runner::a_closed_port();
    let bound = serde_json::from_value(json!({
        "deviceName": "mcp-release", "kind": "simulator", "udid": BOUND,
        "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    let devices_dir = machine.path().join("devices");
    smix_simctl::registry::SimRegistry::register(&devices_dir, "mcp-release", bound)
        .expect("register in the test's machine directory");
    let mut runners = Vec::new();
    for (n, udid) in devices.iter().enumerate() {
        let runner = StandIn::called(&format!("xcodebuild-{n}"), machine.path());
        let row = Resource::Runner {
            port,
            proc: runner.proc.clone(),
            bundle: None,
            log: None,
        };
        add_resource(&leases, udid, row).expect("record the runner");
        runners.push(runner);
    }
    let mut server = Server::start_with(&[
        ("HOME", machine.path().display().to_string()),
        ("SMIX_MACHINE_DIR", machine.path().display().to_string()),
        ("SMIX_UDID", BOUND.into()),
        ("SMIX_RUNNER_PORT", port.to_string()),
    ])
    .shaken();
    let (reply, _) = tool(&mut server, 2, "smix_release", json!({}));
    let recorded = devices
        .iter()
        .map(|udid| read(&leases, udid).expect("the ledger reads").is_some())
        .collect();
    (reply, runners.iter().map(StandIn::runs).collect(), recorded)
}

// red when the release ends what is on the port instead of the device's own
#[test]
fn a_release_leaves_another_device_s_runner_on_the_port() {
    let (reply, running, recorded) = released(&[BOUND, OTHER]);
    assert_eq!(running, [false, true], "{reply}");
    assert_eq!(recorded, [false, true], "{reply}");
    let said = result(&reply);
    assert_eq!(said["verified"], false, "{reply}");
    assert!(
        reply
            .to_string()
            .contains(&format!("the ledger also records {OTHER}'s runner on it")),
        "{reply}"
    );

    // the bound device's runner went before, and the port is another's now
    let (reply, running, recorded) = released(&[OTHER]);
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!((running, recorded), (vec![true], vec![true]), "{reply}");
    assert!(
        reply.to_string().contains(&format!(
            "no runner was recorded for {BOUND}, so none was stopped"
        )),
        "{reply}"
    );
}

// red when an emulator's runner is looked for among the iOS ones
#[test]
fn an_emulator_s_runner_is_stopped_through_adb() {
    let machine = tempfile::tempdir().expect("test machine directory");
    smix_lease::store::record_boot(
        &LeaseDir::at(machine.path().join("leases")),
        "emulator-6600",
        true,
    )
    .expect("record the boot");
    let mut server = Server::start_with(&[
        ("HOME", machine.path().display().to_string()),
        ("SMIX_MACHINE_DIR", machine.path().display().to_string()),
        ("SMIX_UDID", "emulator-6600".into()),
    ])
    .shaken();
    let (reply, _) = tool(&mut server, 2, "smix_release", json!({}));
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.starts_with("runner down: ") && said.contains("adb"),
        "{reply}"
    );
    assert!(!said.contains("no runner was recorded for"), "{reply}");
}

#[test]
fn an_emulator_somebody_else_holds_keeps_its_runner() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let leases = LeaseDir::at(machine.path().join("leases"));
    let holder = StandIn::called("somebody", machine.path());
    smix_lease::store::record_boot(&leases, "emulator-6600", true).expect("record the boot");
    smix_lease::store::set_holder(&leases, "emulator-6600", holder.proc.clone())
        .expect("record the holder");
    let mut server = Server::start_with(&[
        ("HOME", machine.path().display().to_string()),
        ("SMIX_MACHINE_DIR", machine.path().display().to_string()),
        ("SMIX_UDID", "emulator-6600".into()),
    ])
    .shaken();
    let (reply, _) = tool(&mut server, 2, "smix_release", json!({}));
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains(&holder.proc.pid.to_string()), "{reply}");
    // refused before anything was asked of the device
    assert!(!said.contains("force-stop"), "{reply}");
    assert!(holder.runs());
}

// red when the binding is dropped before the runner has stopped
#[test]
fn a_release_that_failed_leaves_the_device_bound_and_can_be_made_again() {
    let machine = tempfile::tempdir().expect("test machine directory");
    smix_lease::store::record_boot(
        &LeaseDir::at(machine.path().join("leases")),
        "emulator-6600",
        true,
    )
    .expect("record the boot");
    let mut server = Server::start_with(&[
        ("HOME", machine.path().display().to_string()),
        ("SMIX_MACHINE_DIR", machine.path().display().to_string()),
        ("SMIX_UDID", "emulator-6600".into()),
    ])
    .shaken();
    let mut failed = 0;
    for id in [2, 4] {
        let (reply, _) = tool(&mut server, id, "smix_release", json!({}));
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(said.starts_with("runner down: "), "{reply}");
        assert!(
            said.ends_with(
                "\nemulator-6600 is still bound to this session: its runner and this session's \
                 hold on the device may still be there. Call smix_release again."
            ),
            "{reply}"
        );
        let (state, _) = tool(&mut server, id + 1, "smix_session_state", json!({}));
        let text = state["result"]["content"][0]["text"].as_str();
        let bound: serde_json::Value = serde_json::from_str(text.expect("a text")).expect("json");
        assert_eq!(bound["udid"], "emulator-6600", "{state}");
        failed += 1;
    }
    assert_eq!(failed, 2);
}

/// Nobody answers for the emulator, so its runner is not this session's to
/// stop.
#[test]
fn a_release_of_an_emulator_that_is_not_ours_touches_nothing_and_keeps_it_bound() {
    let (port, _runner, machine, leases) = another::machine(env!("CARGO_PKG_VERSION"));
    another::adb(machine.path(), "");
    std::fs::remove_dir_all(leases.path()).expect("no record of the boot");
    let mut server = another::serve(machine.path(), Some(another::OURS), port);
    let (reply, _) = tool(&mut server, 2, "smix_release", json!({}));
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("was not started by smix"), "{reply}");
    let asked = std::fs::read_to_string(machine.path().join("asked")).unwrap_or_default();
    assert_eq!(asked, "");
    let (state, _) = tool(&mut server, 3, "smix_session_state", json!({}));
    assert!(state.to_string().contains(another::OURS), "{state}");
}

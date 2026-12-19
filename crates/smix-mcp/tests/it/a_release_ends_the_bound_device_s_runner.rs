//! `smix_release` gives back the device the session is bound to. It ended
//! the runner on the bound port, whichever device that had become by then,
//! and kept the lease when the ledgers recorded two runners there.
//!
//! The ledgers are in a machine directory of the test's own, and the
//! runners in them are scripts the test starts.

use super::a_fill_that_reads_other_text_is_an_error::{result, tool};
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, add_resource, read};
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const BOUND: &str = "00000000-0000-4000-8000-0000000006A1";
const OTHER: &str = "00000000-0000-4000-8000-0000000006A2";

struct StandIn {
    child: Child,
    proc: ProcIdentity,
}

impl StandIn {
    fn called(name: &str, dir: &Path) -> Self {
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

    fn runs(&self) -> bool {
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
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .expect("an ephemeral port")
        .port();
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

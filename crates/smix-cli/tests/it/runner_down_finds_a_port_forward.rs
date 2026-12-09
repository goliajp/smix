//! `smix runner down` finds a port forward that was recorded without a
//! runner.
//!
//! A bring-up on a phone records its port forwarder before `xcodebuild`
//! starts. When the build failed the runner's row was dropped and the
//! forwarder's stayed, and `runner down` looked for a runner row only:
//! by port it found nothing to stop, by device it said no runner was
//! recorded, and the forwarder kept the port. The ledgers here are
//! written into a machine directory of the test's own, the forwarder is a
//! `sleep` the test starts, and the identifiers are made up.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::{a_workspace, result_with, verified};
use serde_json::json;
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE002E";

/// The `sleep`s a test started, killed when it ends however it ends.
struct Sleepers(Vec<Child>);

impl Drop for Sleepers {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Sleepers {
    /// Start one and give back how the ledger identifies it.
    fn one_more(&mut self) -> ProcIdentity {
        let child = Command::new("sleep").arg("300").spawn().expect("sleep");
        let pid = child.id();
        self.0.push(child);
        // between fork and exec the child's command line is still this test's
        let started = std::time::Instant::now();
        loop {
            let id = smix_lease::holder::identify_checked(pid)
                .expect("the table answers")
                .expect("identify the sleeper");
            if id.cmd.contains("sleep") || started.elapsed() > Duration::from_secs(5) {
                return id;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Whether the sleeper with `pid` has ended, asked for up to `limit`.
    fn ended_within(&mut self, pid: u32, limit: Duration) -> bool {
        let child = self
            .0
            .iter_mut()
            .find(|c| c.id() == pid)
            .expect("a sleeper this test started");
        let started = std::time::Instant::now();
        loop {
            if child.try_wait().expect("poll the sleeper").is_some() {
                return true;
            }
            if started.elapsed() > limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// A holder that is not running: nobody is driving the device.
fn nobody() -> ProcIdentity {
    ProcIdentity {
        pid: 999_999,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "smix runner up --device a-phone".into(),
    }
}

/// A ledger for [`PHONE`] that records a port forward and no runner.
fn a_forward_left_recorded(m: &Path, port: u16, forwarder: &ProcIdentity, holder: ProcIdentity) {
    let leases = LeaseDir::at(m.join("leases"));
    smix_lease::store::add_resource(
        &leases,
        PHONE,
        Resource::PortForward {
            local_port: port,
            device_port: port,
            proc: forwarder.clone(),
        },
    )
    .expect("record the forward");
    smix_lease::store::set_holder(&leases, PHONE, holder).expect("name the holder");
}

fn recorded_forwards(m: &Path) -> usize {
    smix_lease::store::read(&LeaseDir::at(m.join("leases")), PHONE)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter(|r| matches!(r, Resource::PortForward { .. }))
        .count()
}

fn registered(m: &Path, alias: &str) {
    smix_simctl::registry::SimRegistry::register(
        &m.join("devices"),
        alias,
        smix_simctl::registry::RegisteredSim {
            device_name: alias.into(),
            udid: PHONE.into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
            runner_bundle_prefix: None,
            kind: smix_simctl::registry::DeviceKind::Simulator,
            destructive_opt_in: false,
        },
    )
    .expect("register on the disposable machine");
}

#[test]
fn down_by_port_stops_a_forward_recorded_with_no_runner_and_says_so() {
    let (m, port) = a_workspace("forward-by-port");
    let mut sleepers = Sleepers(Vec::new());
    let forwarder = sleepers.one_more();
    a_forward_left_recorded(&m, port, &forwarder, nobody());
    assert_eq!(recorded_forwards(&m), 1, "the forward is recorded first");

    let port_text = port.to_string();
    let mut c = smix(&m, &["runner", "down", "--runner-port", &port_text]);
    c.env("HOME", &*m).current_dir(&*m);
    let said = result_with(c, "runner down", &[]);

    assert!(
        sleepers.ended_within(forwarder.pid, Duration::from_secs(10)),
        "the forwarder recorded on port {port} (pid {}) is still running after \
         `runner down --runner-port {port}`: {said}",
        forwarder.pid
    );
    assert_eq!(
        recorded_forwards(&m),
        0,
        "the ledger still records the forward: {said}"
    );
    assert_eq!(
        said["before"],
        json!({ "forward": forwarder.pid }),
        "the result does not say which forward was recorded before the stop: {said}"
    );
    assert_eq!(
        said["after"],
        json!({ "port": port, "recorded": false, "answers": false, "forward": null }),
        "{said}"
    );
    assert_eq!(said["device"]["id"], PHONE, "{said}");
    verified(&said);
}

#[test]
fn down_by_device_stops_a_forward_recorded_with_no_runner() {
    let (m, port) = a_workspace("forward-by-device");
    registered(&m, "a-phone");
    let mut sleepers = Sleepers(Vec::new());
    let forwarder = sleepers.one_more();
    a_forward_left_recorded(&m, port, &forwarder, nobody());

    let mut c = smix(&m, &["runner", "down", "--device", "a-phone"]);
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    let out = c.output().expect("smix runs");
    let said = text(&out);

    assert!(
        out.status.success(),
        "`runner down --device` did not find the forward recorded for the device:\n{said}"
    );
    assert!(
        sleepers.ended_within(forwarder.pid, Duration::from_secs(10)),
        "the forwarder recorded for the device (pid {}) is still running:\n{said}",
        forwarder.pid
    );
    assert_eq!(recorded_forwards(&m), 0, "{said}");
    assert!(
        said.contains(&format!(
            "stopping port forward on {port}: pid={}",
            forwarder.pid
        )),
        "the output does not say what was stopped:\n{said}"
    );
}

#[test]
fn a_device_with_neither_a_runner_nor_a_forward_keeps_its_sentence() {
    let (m, _) = a_workspace("forward-neither");
    registered(&m, "a-phone");
    let mut c = smix(&m, &["runner", "down", "--device", "a-phone"]);
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    let out = c.output().expect("smix runs");
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains("no runner is recorded for a-phone, so nothing was stopped"),
        "{said}"
    );
}

#[test]
fn a_forward_on_a_device_somebody_else_drives_is_refused_by_name_until_taken_over() {
    let (m, port) = a_workspace("forward-held");
    let mut sleepers = Sleepers(Vec::new());
    let forwarder = sleepers.one_more();
    let holder = sleepers.one_more();
    a_forward_left_recorded(&m, port, &forwarder, holder.clone());

    let port_text = port.to_string();
    let down = |more: &[&str]| {
        let mut args = vec!["runner", "down", "--runner-port", &port_text];
        args.extend(more);
        let mut c = smix(&m, &args);
        c.env("HOME", &*m)
            .env_remove("SMIX_RUNNER_PORT")
            .current_dir(&*m);
        c.output().expect("smix runs")
    };

    let out = down(&[]);
    let said = text(&out);
    assert!(
        !out.status.success() && said.contains(&format!("pid {}", holder.pid)),
        "`runner down` did not refuse by naming who drives the forward's device:\n{said}"
    );
    assert!(
        !sleepers.ended_within(forwarder.pid, Duration::from_millis(200)),
        "the forwarder was stopped under a refusal:\n{said}"
    );
    assert_eq!(
        recorded_forwards(&m),
        1,
        "the row went with a refusal:\n{said}"
    );

    let out = down(&["--take-over"]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        sleepers.ended_within(forwarder.pid, Duration::from_secs(10)),
        "`--take-over` did not stop the forwarder:\n{said}"
    );
    assert_eq!(recorded_forwards(&m), 0, "{said}");
}

/// A port typed beside the device that is not the forward's was refused
/// in the words for a runner, of which there is none.
#[test]
fn a_port_that_is_not_the_forward_s_is_refused_in_the_forward_s_name() {
    let (m, port) = a_workspace("forward-other-port");
    registered(&m, "a-phone");
    let mut sleepers = Sleepers(Vec::new());
    let forwarder = sleepers.one_more();
    a_forward_left_recorded(&m, port, &forwarder, nobody());

    let other = if port == 22087 { 22089 } else { 22087 }.to_string();
    let mut c = smix(
        &m,
        &[
            "runner",
            "down",
            "--device",
            "a-phone",
            "--runner-port",
            &other,
        ],
    );
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    let out = c.output().expect("smix runs");
    let said = text(&out);

    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains(&format!(
            "a-phone has no runner recorded, only a port forward on port {port}, not {other}"
        )),
        "the refusal does not say what is recorded:\n{said}"
    );
    assert!(
        !said.contains("the runner recorded for a-phone"),
        "the refusal speaks of a runner the ledger does not record:\n{said}"
    );
    assert!(
        !sleepers.ended_within(forwarder.pid, Duration::from_millis(200)),
        "the forwarder was stopped under a refusal:\n{said}"
    );
    assert_eq!(recorded_forwards(&m), 1, "{said}");
}

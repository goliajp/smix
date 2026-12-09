//! `smix runner down` asks whose run is on the device before stopping it.
//!
//! The holder check has its own tests; this one pins that `down` still
//! asks it. The ledger is fabricated in a disposable machine directory,
//! the holder is a `sleep` this test starts, and the runner row names a
//! pid nothing has.

use std::process::{Command, Output};

use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};

const UDID: &str = "0F0F0F0F-5555-6666-7777-888888888888";

fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    // between fork and exec the child's command line is still this test's
    let started = std::time::Instant::now();
    let identity = loop {
        let id = smix_lease::holder::identify_checked(child.id())
            .expect("the table answers")
            .expect("identify the stranger");
        if id.cmd.contains("sleep") || started.elapsed() > std::time::Duration::from_secs(5) {
            break id;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    (child, identity)
}

fn down(machine: &std::path::Path, port: u16) -> Output {
    Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["runner", "down", "--runner-port", &port.to_string()])
        .env("SMIX_MACHINE_DIR", machine)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("run smix")
}

#[test]
fn down_refuses_while_another_live_process_holds_the_device() {
    let machine = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(machine.path().join("leases"));
    // a port nothing listens on: the refusal is read from the ledger alone
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        l.local_addr().expect("addr").port()
    };
    let runner = ProcIdentity {
        pid: 999_999,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "xcodebuild test".into(),
    };
    smix_lease::store::add_resource(
        &leases,
        UDID,
        Resource::Runner {
            port,
            proc: runner,
            bundle: None,
            log: None,
        },
    )
    .expect("record the runner");
    let (mut child, stranger) = a_live_stranger();
    smix_lease::store::set_holder(&leases, UDID, stranger.clone()).expect("record the holder");

    let out = down(machine.path(), port);
    let alive = child.try_wait().expect("poll the stranger").is_none();
    let _ = child.kill();
    let _ = child.wait();

    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "down did not refuse:\n{said}");
    assert!(
        said.contains(&format!("pid {}", stranger.pid)),
        "the refusal names the holder:\n{said}"
    );
    assert!(alive, "the holder's process was left running");
    let st =
        smix_capsule::runner_state::find(&leases, smix_capsule::runner_state::Lookup::Port(port))
            .expect("read the ledger");
    assert!(
        st.is_some(),
        "the runner row is still recorded after a refused down"
    );
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    l.local_addr().expect("addr").port()
}

/// A disposable machine directory that is also a workspace to run in:
/// the runner verbs look for a `.smix/` above the working directory.
fn a_machine_to_run_in() -> tempfile::TempDir {
    let machine = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(machine.path().join(".smix")).expect("a workspace");
    machine
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `SMIX_RUNNER_PORT` names one port, and a bare `runner down` under it
/// addresses the runner on that port: it says where the port came from,
/// and whoever holds that runner's device is still asked first.
#[test]
fn a_bare_down_under_the_port_variable_says_so_and_still_asks_who_holds_it() {
    let machine = a_machine_to_run_in();
    let leases = LeaseDir::at(machine.path().join("leases"));
    let port = free_port();
    smix_lease::store::add_resource(
        &leases,
        UDID,
        Resource::Runner {
            port,
            proc: ProcIdentity {
                pid: 999_999,
                started_at: "Thu Sep 24 10:00:00 2026".into(),
                cmd: "xcodebuild test".into(),
            },
            bundle: None,
            log: None,
        },
    )
    .expect("record the runner");
    let (mut child, stranger) = a_live_stranger();
    smix_lease::store::set_holder(&leases, UDID, stranger.clone()).expect("record the holder");

    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["runner", "down"])
        .current_dir(machine.path())
        .env("SMIX_MACHINE_DIR", machine.path())
        .env("HOME", machine.path())
        .env("SMIX_RUNNER_PORT", port.to_string())
        .output()
        .expect("run smix");
    let alive = child.try_wait().expect("poll the stranger").is_none();
    let _ = child.kill();
    let _ = child.wait();

    let said = said(&out);
    assert!(!out.status.success(), "down did not refuse:\n{said}");
    assert!(
        said.contains(&format!("pid {}", stranger.pid)),
        "the refusal names the holder of the runner on the variable's port:\n{said}"
    );
    assert!(alive, "the holder's process was left running");
    assert!(
        said.contains(&format!("port {port}")) && said.contains("from SMIX_RUNNER_PORT"),
        "the output says which port was taken from the environment:\n{said}"
    );
}

/// A port typed on the command line is a typed port whatever the
/// environment holds. With the variable set to the same number it used to
/// be taken for the shell's default and dropped, and the command answered
/// with an instruction to type what had just been typed.
#[test]
fn a_port_typed_beside_a_device_counts_when_the_variable_holds_the_same_one() {
    let machine = a_machine_to_run_in();
    smix_simctl::registry::SimRegistry::register(
        &machine.path().join("devices"),
        "sim-typed-port",
        smix_simctl::registry::RegisteredSim {
            device_name: "sim-typed-port".into(),
            udid: UDID.into(),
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
    // nothing listens here and nothing is recorded: there is no runner to end
    let port = free_port();
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args([
            "runner",
            "down",
            "--device",
            "sim-typed-port",
            "--runner-port",
            &port.to_string(),
            "--include-unrecorded",
        ])
        .current_dir(machine.path())
        .env("SMIX_MACHINE_DIR", machine.path())
        .env("HOME", machine.path())
        .env("SMIX_RUNNER_PORT", port.to_string())
        .output()
        .expect("run smix");
    let said = said(&out);
    assert!(
        !said.contains("no runner is recorded"),
        "the typed port was dropped and the answer says to type it:\n{said}"
    );
    assert!(
        out.status.success() && said.contains(&format!("port {port} closed")),
        "the typed port is the one addressed:\n{said}"
    );
}

/// `down` stops one runner. With neither a device nor a port it used to
/// stop whatever answered on the default port, somebody else's included.
#[test]
fn down_with_neither_a_device_nor_a_port_stops_nothing() {
    let machine = a_machine_to_run_in();
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["runner", "down"])
        .current_dir(machine.path())
        .env("SMIX_MACHINE_DIR", machine.path())
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("run smix");
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("--device <DEVICE> or --runner-port <PORT>")
            && said.contains("Nothing was stopped"),
        "the refusal says how to name the runner:\n{said}"
    );
}

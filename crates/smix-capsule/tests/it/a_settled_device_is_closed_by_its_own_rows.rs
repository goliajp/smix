//! What a dead holder left on a device, settled through the executor the CLI
//! and the MCP server hand to the lease: the device's own rows are closed,
//! whoever else is recorded on its port by now.

use super::standins::{CASE, Started, bring_up_in, ended, executable, rows, running};
use smix_capsule::reconcile::Reconciler;
use smix_lease::store::{LeaseDir, add_resource, read, set_holder};
use smix_lease::{CleanupExecutor, ProcIdentity, Resource};
use std::path::Path;

const LEFT: &str = "SETTLED-ROWS-LEFT";
const OTHER: &str = "SETTLED-ROWS-OTHER";
const MODULE: &str = "a_settled_device_is_closed_by_its_own_rows";

fn runner(port: u16, proc: ProcIdentity) -> Resource {
    Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    }
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    l.local_addr().expect("addr").port()
}

/// In the process of its own: settle [`LEFT`] and say what each close said.
fn settle() {
    let leases = LeaseDir::at(std::env::current_dir().expect("cwd").join("leases"));
    let lease = read(&leases, LEFT).expect("read").expect("its ledger");
    for report in Reconciler.execute(LEFT, &smix_lease::plan_cleanup(&lease)) {
        println!("clean={} {}", report.clean, report.line);
    }
}

/// [`LEFT`], whose holder is gone, with `proc` recorded as its runner.
fn left_with(root: &Path, port: u16, proc: ProcIdentity) -> LeaseDir {
    let leases = LeaseDir::at(root.join("leases"));
    add_resource(&leases, LEFT, runner(port, proc)).expect("record the runner");
    set_holder(&leases, LEFT, ended()).expect("its holder is gone");
    leases
}

// red when the runner of a settled device is looked up by its port
#[test]
fn another_device_s_runner_on_the_port_is_left_running() {
    if std::env::var(CASE).is_ok() {
        return settle();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let port = free_port();
    let leases = left_with(root, port, ended());
    executable(&root.join("xcodebuild"), "while :; do sleep 0.1; done");
    let child = std::process::Command::new(root.join("xcodebuild"))
        .spawn()
        .expect("start the other's runner");
    let pid = child.id();
    let _started = Started {
        pid_files: Vec::new(),
        children: vec![child],
    };
    // between fork and exec the child's command line is still this test's
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(10));
    let other = loop {
        let look = deadline.look();
        let id = smix_lease::holder::identify_checked(pid)
            .expect("the table answers")
            .expect("it runs");
        if id.cmd.contains("xcodebuild") {
            break id;
        }
        assert!(!deadline.passed_by(look), "{id:?}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    add_resource(&leases, OTHER, runner(port, other)).expect("record the other");

    let name = format!("{MODULE}::another_device_s_runner_on_the_port_is_left_running");
    let said = bring_up_in(root, &name, "settle", &[]);
    assert!(running(pid), "the other device's runner was ended:\n{said}");
    assert_eq!(rows(root, OTHER, |_| true), 1, "{said}");
    assert_eq!(rows(root, LEFT, |_| true), 0, "{said}");
    assert!(
        said.contains(&format!(
            "clean=true runner on port {port}: launcher already exited; its row was dropped, and \
             the port was not asked: {OTHER}'s runner is also recorded on it"
        )),
        "{said}"
    );
}

/// The launcher being gone does not end the settling: what it left may still
/// hold the device.
#[test]
fn a_dead_launcher_alone_on_its_port_still_gets_the_port_cleared() {
    if std::env::var(CASE).is_ok() {
        return settle();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    left_with(dir.path(), free_port(), ended());
    let name = format!("{MODULE}::a_dead_launcher_alone_on_its_port_still_gets_the_port_cleared");
    let said = bring_up_in(dir.path(), &name, "settle", &[]);
    assert!(
        said.contains("clean=true") && said.contains("already exited; cleared the port"),
        "{said}"
    );
    assert_eq!(rows(dir.path(), LEFT, |_| true), 0, "{said}");
}

/// A pid that is something else's by now is not signalled: it is this test's
/// own process, which would not live to say so.
#[test]
fn a_recycled_pid_is_never_signalled() {
    if std::env::var(CASE).is_ok() {
        return settle();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let reused = ProcIdentity {
        pid: std::process::id(),
        ..ended()
    };
    left_with(dir.path(), free_port(), reused);
    let name = format!("{MODULE}::a_recycled_pid_is_never_signalled");
    let said = bring_up_in(dir.path(), &name, "settle", &[]);
    assert!(
        said.contains("clean=true") && said.contains("pid was reused"),
        "{said}"
    );
}

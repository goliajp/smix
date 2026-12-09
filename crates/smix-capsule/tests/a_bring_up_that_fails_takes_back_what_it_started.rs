//! A bring-up that ends without a runner takes back what it started.
//!
//! On a phone `runner up` starts a port forwarder before `xcodebuild`, as
//! a process of its own so that it outlives a `runner up` that worked. It
//! outlived one that failed as well: the build exited 65, the command
//! said so and returned, and the forwarder stayed on the port with
//! nothing behind it. On Android the same bring-up leaves an `adb
//! forward` rule, and after a timeout the `am instrument -w` it started.
//!
//! Each case runs the real bring-up in a process of its own, under a
//! disposable machine directory, with stand-ins on `PATH` for the tools
//! it starts. No device is asked anything.
#![cfg(unix)]

use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, machine_leases, up_on_with,
};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE001E";
const EMULATOR: &str = "emulator-5998";
const CASE: &str = "SMIX_TEST_BRING_UP_CASE";

fn executable(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("write a stand-in");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// A stand-in that writes its pid beside itself and then only waits.
const WAITS: &str = "echo $$ >> \"$0.pids\"\nexec sleep 300";

fn pids_in(file: &Path) -> Vec<u32> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

/// Kills, when the test ends however it ends, every process whose pid a
/// stand-in wrote into one of these files, and the children given to it.
struct Started {
    pid_files: Vec<PathBuf>,
    children: Vec<std::process::Child>,
}

impl Drop for Started {
    fn drop(&mut self) {
        for pid in self.pid_files.iter().flat_map(|f| pids_in(f)) {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn running(pid: u32) -> bool {
    smix_lease::holder::identify_checked(pid)
        .expect("the process table answers")
        .is_some()
}

fn gone_within(pid: u32, limit: Duration) -> bool {
    let deadline = smix_adb::wait::Deadline::after(limit);
    loop {
        let look = deadline.look();
        if !running(pid) {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Run the test `name` again in `root` as the process that brings a
/// runner up, and give back everything it said.
fn bring_up_in(root: &Path, name: &str, case: &str, env: &[(&str, &str)]) -> String {
    let out: Output = Command::new(std::env::current_exe().expect("this test's binary"))
        .args(["--exact", name, "--nocapture"])
        .current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.display(),
                root.join("sdk/platform-tools").display()
            ),
        )
        .env("ANDROID_HOME", root.join("sdk"))
        .env("SMIX_MACHINE_DIR", root)
        .env(CASE, case)
        .envs(env.iter().copied())
        .output()
        .expect("run the bring-up");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "the bring-up process failed:\n{said}");
    said
}

fn forwards(leases: &LeaseDir, device: &str) -> Vec<(u16, ProcIdentity)> {
    smix_lease::store::read(leases, device)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter_map(|r| {
            if let Resource::PortForward {
                local_port, proc, ..
            } = r
            {
                Some((*local_port, proc.clone()))
            } else {
                None
            }
        })
        .collect()
}

/// The bring-up itself, in the process `bring_up_in` started.
fn the_phone_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    // stands where the forwarder's listener would be: takes a connection
    // and says nothing, as a pipe to a device with no runner does
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });
    let result = up_on_with(
        &mut BringUpForwardingThrough(&root.join("forwarder")),
        &machine_leases().expect("a machine directory"),
        &root,
        PHONE,
        port,
        Some("dev.fixture"),
        Some(&root.join("Runner.xcodeproj")),
        UpOptions::default(),
        RunnerTarget::Physical {
            team: "TEAM000000",
            bundle_prefix: None,
        },
    );
    println!("bring-up ended: {result:?}");
}

fn a_phone_checkout(xcodebuild: &str) -> (tempfile::TempDir, Started) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir(root.join("Runner.xcodeproj")).expect("a project to name");
    executable(&root.join("forwarder"), WAITS);
    executable(&root.join("xcodebuild"), xcodebuild);
    let started = Started {
        pid_files: vec![root.join("forwarder.pids"), root.join("xcodebuild.pids")],
        children: Vec::new(),
    };
    (dir, started)
}

fn the_forwarder_is_gone_and_unrecorded(root: &Path, said: &str) {
    let started = pids_in(&root.join("forwarder.pids"));
    assert_eq!(
        started.len(),
        1,
        "one bring-up starts one port forwarder:\n{said}"
    );
    assert!(
        gone_within(started[0], Duration::from_secs(10)),
        "the port forwarder this bring-up started (pid {}) is still running after it \
         ended without a runner:\n{said}",
        started[0]
    );
    let rows = forwards(&LeaseDir::at(root.join("leases")), PHONE);
    assert!(
        rows.is_empty(),
        "the ledger still records a port forward after the bring-up that started it \
         ended without a runner: {rows:?}\n{said}"
    );
}

#[test]
fn a_build_that_fails_on_a_phone_takes_its_port_forwarder_with_it() {
    if std::env::var(CASE).is_ok() {
        return the_phone_bring_up();
    }
    // a build takes a moment to fail: long enough to be recorded first
    let (dir, _started) = a_phone_checkout("echo 'error: no signing team'\nsleep 2\nexit 65");
    let said = bring_up_in(
        dir.path(),
        "a_build_that_fails_on_a_phone_takes_its_port_forwarder_with_it",
        "phone",
        &[],
    );
    assert!(
        said.contains("xcodebuild exited early"),
        "the bring-up did not end at the failed build:\n{said}"
    );
    the_forwarder_is_gone_and_unrecorded(dir.path(), &said);
}

#[test]
fn a_runner_that_never_answers_on_a_phone_takes_its_port_forwarder_with_it() {
    if std::env::var(CASE).is_ok() {
        return the_phone_bring_up();
    }
    let (dir, _started) = a_phone_checkout(WAITS);
    let said = bring_up_in(
        dir.path(),
        "a_runner_that_never_answers_on_a_phone_takes_its_port_forwarder_with_it",
        "phone",
        &[("SMIX_RUNNER_UP_TIMEOUT_SECS", "2")],
    );
    assert!(
        said.contains("did not become usable within 2s"),
        "the bring-up did not end at its time limit:\n{said}"
    );
    the_forwarder_is_gone_and_unrecorded(dir.path(), &said);
}

/// A `sleep` this test started, as the ledger identifies it.
fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = Command::new("sleep").arg("300").spawn().expect("sleep");
    // between fork and exec the child's command line is still this test's
    let deadline = smix_adb::wait::Deadline::after(Duration::from_secs(5));
    let identity = loop {
        let look = deadline.look();
        let id = smix_lease::holder::identify_checked(child.id())
            .expect("the table answers")
            .expect("identify the stranger");
        if id.cmd.contains("sleep") || deadline.passed_by(look) {
            break id;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    (child, identity)
}

/// A second forwarder cannot bind the port the first one holds, and the
/// wait for "the port answers" is satisfied by the first: the bring-up
/// went on, and the ledger's one row was rewritten to name a process
/// that had already failed to bind.
#[test]
fn a_port_forward_already_recorded_and_running_stops_a_second_bring_up() {
    if std::env::var(CASE).is_ok() {
        return the_phone_bring_up();
    }
    let (dir, mut started) = a_phone_checkout("exit 65");
    let root = dir.path();
    let leases = LeaseDir::at(root.join("leases"));
    let (child, stranger) = a_live_stranger();
    started.children.push(child);
    smix_lease::store::add_resource(
        &leases,
        PHONE,
        Resource::PortForward {
            local_port: 22195,
            device_port: 22195,
            proc: stranger.clone(),
        },
    )
    .expect("record the first forward");

    let said = bring_up_in(
        root,
        "a_port_forward_already_recorded_and_running_stops_a_second_bring_up",
        "phone",
        &[],
    );
    assert!(
        said.contains(&format!("pid {}", stranger.pid)) && said.contains("already recorded"),
        "the bring-up did not refuse by naming the forward already recorded:\n{said}"
    );
    assert_eq!(
        pids_in(&root.join("forwarder.pids")),
        Vec::<u32>::new(),
        "a second forwarder was started beside the recorded one:\n{said}"
    );
    assert!(
        running(stranger.pid),
        "the forward already recorded was stopped:\n{said}"
    );
    assert_eq!(
        forwards(&leases, PHONE),
        vec![(22195, stranger)],
        "the ledger no longer names the forward recorded first:\n{said}"
    );
}

/// The Android bring-up, in the process `bring_up_in` started.
fn the_emulator_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    let leases = machine_leases().expect("a machine directory");
    smix_lease::store::record_claim(
        &leases,
        EMULATOR,
        "a made-up emulator behind a stand-in adb",
    )
    .expect("claim it");
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    println!("host-port={port}");
    let result = smix_capsule::runner_android::up_with_options(
        &root,
        EMULATOR,
        port,
        &smix_capsule::runner_android::UpOptions {
            timeout_secs: 3,
            ..Default::default()
        },
    );
    println!("bring-up ended: {result:?}");
}

/// A checkout with a built APK to install and an `adb` that answers for
/// one emulator, writes down every call, and runs `instrument` when asked
/// for `am instrument`.
fn an_emulator_checkout(instrument: &str) -> (tempfile::TempDir, Started) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    let apk = root.join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let tools = root.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    executable(
        &tools.join("adb"),
        &format!(
            "echo \"$*\" >> \"$0.trace\"\n\
             case \"$*\" in\n\
             version) echo 'Android Debug Bridge version 1.0.41' ;;\n\
             devices*) printf 'List of devices attached\\n{EMULATOR}\\tdevice\\n' ;;\n\
             *'am instrument'*)\n{instrument}\n;;\n\
             esac"
        ),
    );
    let started = Started {
        pid_files: vec![tools.join("adb.pids")],
        children: Vec::new(),
    };
    (dir, started)
}

/// What the stand-in `adb` was asked, in order, and the host port the
/// bring-up forwarded.
fn asked_of_adb(root: &Path, said: &str) -> (Vec<String>, String) {
    let port = said
        .lines()
        .find_map(|l| l.strip_prefix("host-port="))
        .unwrap_or_else(|| panic!("the bring-up did not say its port:\n{said}"))
        .to_string();
    let trace = std::fs::read_to_string(root.join("sdk/platform-tools/adb.trace"))
        .expect("the stand-in adb was asked nothing");
    (trace.lines().map(str::to_string).collect(), port)
}

fn the_forward_was_made_then_removed(calls: &[String], port: &str, said: &str) {
    let made = calls
        .iter()
        .position(|c| c.ends_with(&format!("forward tcp:{port} tcp:28080")));
    let removed = calls
        .iter()
        .position(|c| c.ends_with(&format!("forward --remove tcp:{port}")));
    assert!(
        made.is_some(),
        "the bring-up never forwarded host port {port}: {calls:#?}\n{said}"
    );
    assert!(
        removed > made,
        "the forward of host port {port} was left in place after the bring-up ended \
         without a runner: {calls:#?}\n{said}"
    );
}

fn no_android_runner_is_recorded(root: &Path, said: &str) {
    let lease = smix_lease::store::read(&LeaseDir::at(root.join("leases")), EMULATOR)
        .expect("read the ledger");
    let rows: Vec<&Resource> = lease
        .iter()
        .flat_map(|l| l.known_resources())
        .filter(|r| matches!(r, Resource::AndroidRunner { .. }))
        .collect();
    assert!(
        rows.is_empty(),
        "the ledger still records a runner after the bring-up ended without one: \
         {rows:?}\n{said}"
    );
}

#[test]
fn an_instrumentation_that_ends_early_leaves_no_adb_forward() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up();
    }
    // it takes a moment to end: long enough to be recorded first
    let (dir, _started) = an_emulator_checkout("sleep 1\necho 'INSTRUMENTATION_FAILED'\nexit 1");
    let said = bring_up_in(
        dir.path(),
        "an_instrumentation_that_ends_early_leaves_no_adb_forward",
        "emulator",
        &[],
    );
    assert!(
        said.contains("instrumentation ended"),
        "the bring-up did not end at the instrumentation's exit:\n{said}"
    );
    let (calls, port) = asked_of_adb(dir.path(), &said);
    the_forward_was_made_then_removed(&calls, &port, &said);
    no_android_runner_is_recorded(dir.path(), &said);
}

#[test]
fn a_runner_that_never_answers_on_android_is_stopped_and_its_forward_removed() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up();
    }
    let (dir, _started) = an_emulator_checkout(WAITS);
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_runner_that_never_answers_on_android_is_stopped_and_its_forward_removed",
        "emulator",
        &[],
    );
    assert!(
        said.contains("did not become healthy within 3s"),
        "the bring-up did not end at its time limit:\n{said}"
    );
    let instrumented = pids_in(&root.join("sdk/platform-tools/adb.pids"));
    assert_eq!(
        instrumented.len(),
        1,
        "one bring-up starts one `am instrument`:\n{said}"
    );
    assert!(
        gone_within(instrumented[0], Duration::from_secs(10)),
        "the `am instrument -w` this bring-up started (pid {}) is still running after \
         it timed out:\n{said}",
        instrumented[0]
    );
    let (calls, port) = asked_of_adb(root, &said);
    assert!(
        calls.iter().any(|c| c.contains("am force-stop")),
        "the instrumentation was not stopped on the device: {calls:#?}\n{said}"
    );
    the_forward_was_made_then_removed(&calls, &port, &said);
    no_android_runner_is_recorded(root, &said);
}

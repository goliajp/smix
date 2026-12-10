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

mod standins;

use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, machine_leases, up_on_with,
};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use standins::{
    CASE, Started, WAITS, a_port_answering_once, answer_as_a_runner, bring_up_in, executable,
    forwards, gone_within, pids_in, running,
};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE001E";
const EMULATOR: &str = "emulator-5998";

/// The bring-up itself, in the process `bring_up_in` started.
fn the_phone_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    let port = a_port_answering_once(root.join("forwarder.pids"));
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
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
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
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
}

/// A checkout with a built APK to install and an `adb` that answers for
/// one emulator, writes down every call, and runs `instrument` when asked
/// for `am instrument`.
fn an_emulator_checkout(instrument: &str) -> (tempfile::TempDir, Started) {
    an_emulator_checkout_stopping(instrument, "exit 0")
}

/// [`an_emulator_checkout`], with what the stand-in `adb` does when asked
/// for `am force-stop`. The runner's process is never on the device: a
/// `pidof` finds nothing.
fn an_emulator_checkout_stopping(
    instrument: &str,
    force_stop: &str,
) -> (tempfile::TempDir, Started) {
    an_emulator_checkout_answering(instrument, &format!("*'am force-stop'*)\n{force_stop}\n;;"))
}

/// [`an_emulator_checkout`], with `arms` of the stand-in `adb`'s `case`
/// over its arguments tried before `pidof`, which finds nothing.
fn an_emulator_checkout_answering(instrument: &str, arms: &str) -> (tempfile::TempDir, Started) {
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
             {arms}\n\
             *pidof*) exit 1 ;;\n\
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

/// The package of the one window the stand-in runner lists: a system
/// dialog holding the focus, with no application window readable behind.
const IN_FRONT: &str = "com.example.dialog";

/// The Android bring-up against a port that answers as a runner from the
/// moment the stand-in `am instrument` is running, and lists no
/// application window.
fn the_emulator_bring_up_of_a_runner_that_sees_no_app() {
    let root = std::env::current_dir().expect("cwd");
    let leases = machine_leases().expect("a machine directory");
    smix_lease::store::record_claim(
        &leases,
        EMULATOR,
        "a made-up emulator behind a stand-in adb",
    )
    .expect("claim it");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let instrumented = root.join("sdk/platform-tools/adb.pids");
    let windows = format!(
        r#"{{"ok":true,"windows":[{{"package":"{IN_FRONT}","type":2,"rootReadable":true,"focused":true}}]}}"#
    );
    std::thread::spawn(move || {
        answer_as_a_runner(&listener, &windows, || instrumented.exists());
    });
    println!("host-port={port}");
    let result = smix_capsule::runner_android::up_with_options(
        &root,
        EMULATOR,
        port,
        &smix_capsule::runner_android::UpOptions {
            timeout_secs: 20,
            ..Default::default()
        },
    );
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
}

fn the_one_instrumentation(root: &Path, said: &str) -> u32 {
    let instrumented = pids_in(&root.join("sdk/platform-tools/adb.pids"));
    assert_eq!(
        instrumented.len(),
        1,
        "one bring-up starts one `am instrument`:\n{said}"
    );
    instrumented[0]
}

/// The server answered and the automation behind it saw no application
/// window: the command failed, and the instrumentation it had started
/// kept running under a ledger row.
#[test]
fn a_runner_that_answers_and_sees_no_app_on_android_is_stopped_and_unrecorded() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up_of_a_runner_that_sees_no_app();
    }
    let (dir, _started) = an_emulator_checkout(WAITS);
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_runner_that_answers_and_sees_no_app_on_android_is_stopped_and_unrecorded",
        "emulator",
        &[],
    );
    assert!(
        said.contains("its automation is not usable"),
        "the bring-up did not end at the runner that sees no app:\n{said}"
    );
    let pid = the_one_instrumentation(root, &said);
    assert!(
        gone_within(pid, Duration::from_secs(10)),
        "the `am instrument -w` this bring-up started (pid {pid}) is still running after \
         the bring-up refused its runner:\n{said}"
    );
    let (calls, port) = asked_of_adb(root, &said);
    let started = calls.iter().position(|c| c.contains("am instrument"));
    let stopped = calls.iter().rposition(|c| c.contains("am force-stop"));
    assert!(
        started.is_some() && stopped > started,
        "the instrumentation this bring-up started was not stopped on the device after \
         it: {calls:#?}\n{said}"
    );
    the_forward_was_made_then_removed(&calls, &port, &said);
    no_android_runner_is_recorded(root, &said);
}

/// The same refusal on a device that does not let the runner be stopped:
/// what stays is named, and the ledger row that finds it is kept.
#[test]
fn a_runner_that_could_not_be_taken_back_on_android_is_named() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up_of_a_runner_that_sees_no_app();
    }
    let (dir, _started) =
        an_emulator_checkout_stopping(WAITS, "echo 'error: device offline' >&2\nexit 1");
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_runner_that_could_not_be_taken_back_on_android_is_named",
        "emulator",
        &[],
    );
    assert!(
        said.contains("its automation is not usable"),
        "the bring-up did not end at the runner that sees no app:\n{said}"
    );
    let pid = the_one_instrumentation(root, &said);
    let (_, port) = asked_of_adb(root, &said);
    let named =
        format!("Left on {EMULATOR}: the runner behind host port {port}, recorded as pid {pid}");
    assert!(
        said.contains(&named),
        "a runner that was not stopped is not named by device, port and pid ({named:?}):\n{said}"
    );
    let lease = smix_lease::store::read(&LeaseDir::at(root.join("leases")), EMULATOR)
        .expect("read the ledger");
    let rows: Vec<(u16, u32)> = lease
        .iter()
        .flat_map(|l| l.known_resources())
        .filter_map(|r| {
            if let Resource::AndroidRunner { port, proc, .. } = r {
                Some((*port, proc.pid))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        rows,
        vec![(port.parse().expect("a port"), pid)],
        "the row that lets `runner down` find the runner left running:\n{said}"
    );
}

/// A runner of another version than this build's.
const ANOTHER_VERSION: &str = "0.0.1";

/// The Android bring-up against a port where a runner of another version
/// answers before the command starts anything.
fn the_emulator_bring_up_replacing_a_runner() {
    use std::io::{Read, Write};
    let root = std::env::current_dir().expect("cwd");
    let leases = machine_leases().expect("a machine directory");
    smix_lease::store::record_claim(
        &leases,
        EMULATOR,
        "a made-up emulator behind a stand-in adb",
    )
    .expect("claim it");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        let body = format!(r#"{{"ok":true,"runnerVersion":"{ANOTHER_VERSION}"}}"#);
        for conn in listener.incoming() {
            let Ok(mut sock) = conn else { return };
            let mut scratch = [0u8; 2048];
            let _ = sock.read(&mut scratch);
            let _ = write!(
                sock,
                "HTTP/1.1 200 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    println!("host-port={port}");
    let result = smix_capsule::runner_android::up_with_options(
        &root,
        EMULATOR,
        port,
        &smix_capsule::runner_android::UpOptions {
            timeout_secs: 20,
            ..Default::default()
        },
    );
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
}

/// A runner of another version answers and the device refuses to stop it:
/// the command ends before it starts anything of its own, and says which
/// runner is still there, on which device and port.
#[test]
fn a_runner_being_replaced_that_could_not_be_stopped_is_named() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up_replacing_a_runner();
    }
    let (dir, _started) =
        an_emulator_checkout_stopping(WAITS, "echo 'error: device offline' >&2\nexit 1");
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_runner_being_replaced_that_could_not_be_stopped_is_named",
        "emulator",
        &[],
    );
    assert!(
        said.contains("the runner being replaced was not stopped"),
        "the bring-up did not end at the runner it could not stop:\n{said}"
    );
    let (calls, port) = asked_of_adb(root, &said);
    let named = format!("Still on {EMULATOR}: the runner that answered on host port {port} before");
    assert!(
        said.contains(&named),
        "the runner left where it was is not named by device and port ({named:?}):\n{said}"
    );
    let own: Vec<&String> = calls
        .iter()
        .filter(|c| c.contains("install") || c.contains("forward") || c.contains("am instrument"))
        .collect();
    assert!(
        own.is_empty(),
        "the command says it installed, forwarded and started nothing: {own:#?}\n{said}"
    );
    assert!(
        calls.iter().any(|c| c.contains("am force-stop")),
        "the stop was never asked of the device: {calls:#?}\n{said}"
    );
    no_android_runner_is_recorded(root, &said);
}

/// The package installs and the device refuses the forward: nothing was
/// started, and the failure says the installed package stays.
#[test]
fn a_forward_that_is_refused_on_android_names_the_package_it_leaves_installed() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up();
    }
    let (dir, _started) = an_emulator_checkout_answering(
        WAITS,
        "*'forward tcp:'*) echo 'error: cannot bind listener' >&2; exit 1 ;;",
    );
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_forward_that_is_refused_on_android_names_the_package_it_leaves_installed",
        "emulator",
        &[],
    );
    assert!(
        said.contains("cannot bind listener"),
        "the bring-up did not end at the refused forward:\n{said}"
    );
    let (calls, _) = asked_of_adb(root, &said);
    assert!(
        calls.iter().any(|c| c.contains("install")),
        "nothing was installed before the forward: {calls:#?}\n{said}"
    );
    assert!(
        !calls.iter().any(|c| c.contains("am instrument")),
        "an instrumentation was started behind a forward that was refused: {calls:#?}\n{said}"
    );
    assert!(
        said.contains(&format!("Nothing was started on {EMULATOR}"))
            && said.contains("installed stays there"),
        "the package left installed on the device is not named:\n{said}"
    );
    no_android_runner_is_recorded(root, &said);
}

/// The runner is stopped and the device refuses to drop the forward: what
/// stays is the forward, and the failure does not call it a runner.
#[test]
fn a_forward_that_could_not_be_removed_on_android_is_named_as_the_forward() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up();
    }
    let (dir, _started) = an_emulator_checkout_answering(
        "sleep 1\necho 'INSTRUMENTATION_FAILED'\nexit 1",
        "*'forward --remove'*) echo 'error: listener not found' >&2; exit 1 ;;",
    );
    let root = dir.path();
    let said = bring_up_in(
        root,
        "a_forward_that_could_not_be_removed_on_android_is_named_as_the_forward",
        "emulator",
        &[],
    );
    assert!(
        said.contains("instrumentation ended"),
        "the bring-up did not end at the instrumentation's exit:\n{said}"
    );
    let (_, port) = asked_of_adb(root, &said);
    let named = format!(
        "Left on {EMULATOR}: the adb forward of host port {port}; the runner itself is stopped"
    );
    assert!(
        said.contains(&named),
        "the forward left in place is not named ({named:?}):\n{said}"
    );
    assert!(
        !said.contains("the runner behind host port"),
        "a runner that was stopped is said to be left:\n{said}"
    );
    let lease = smix_lease::store::read(&LeaseDir::at(root.join("leases")), EMULATOR)
        .expect("read the ledger");
    let kept = lease
        .iter()
        .flat_map(|l| l.known_resources())
        .filter(|r| matches!(r, Resource::AndroidRunner { .. }))
        .count();
    assert_eq!(
        kept, 1,
        "the row `runner down` finds the forward by was not kept:\n{said}"
    );
}

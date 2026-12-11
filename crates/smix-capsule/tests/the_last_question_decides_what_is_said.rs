//! The question a bring-up and a teardown ask last is the one their
//! answer comes from.
//!
//! An Android bring-up waits for `/health` and then asks what the
//! runner's automation sees; an iOS teardown stops what it found and then
//! reads the port. Each of those second questions is one call, and with
//! the call gone both commands still compile, still run, and say the
//! runner is up, or the port closed, about a runner that sees nothing or
//! a port that still answers.
//!
//! Each case runs the real command in a process of its own, under a
//! disposable machine directory, against a listener of that process. No
//! device is asked anything.
#![cfg(unix)]

mod standins;

use smix_capsule::runner::machine_leases;
use standins::{CASE, Started, WAITS, answer_as_a_runner, bring_up_in, executable};

const EMULATOR: &str = "emulator-5996";
/// The package of the one window the stand-in runner lists: a system
/// dialog holding the focus, with no application window readable behind.
const IN_FRONT: &str = "com.example.dialog";

fn a_listener() -> (std::net::TcpListener, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    (listener, port)
}

fn the_port_said(said: &str) -> u16 {
    said.lines()
        .find_map(|l| l.strip_prefix("host-port="))
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("the command did not say its port:\n{said}"))
}

/// The Android bring-up, in the process `bring_up_in` started. The port
/// is held from the start and answers as a runner from the moment the
/// stand-in `am instrument` is running.
fn the_emulator_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    let leases = machine_leases().expect("a machine directory");
    smix_lease::store::record_claim(
        &leases,
        EMULATOR,
        "a made-up emulator behind a stand-in adb",
    )
    .expect("claim it");
    let (listener, port) = a_listener();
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

#[test]
fn an_android_runner_that_answers_and_sees_no_app_is_not_reported_up() {
    if std::env::var(CASE).is_ok() {
        return the_emulator_bring_up();
    }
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
            "case \"$*\" in\n\
             version) echo 'Android Debug Bridge version 1.0.41' ;;\n\
             devices*) printf 'List of devices attached\\n{EMULATOR}\\tdevice\\n' ;;\n\
             *'am instrument'*)\n{WAITS}\n;;\n\
             esac"
        ),
    );
    let _started = Started {
        pid_files: vec![tools.join("adb.pids")],
        children: Vec::new(),
    };

    let said = bring_up_in(
        root,
        "an_android_runner_that_answers_and_sees_no_app_is_not_reported_up",
        "emulator",
        &[],
    );
    let port = the_port_said(&said);
    assert!(
        said.contains(&format!(
            "bring-up ended: Err(\"the runner answers /health on {port} but its automation is not usable"
        )),
        "the runner's server answered and its automation saw no application window, and \
         the bring-up did not end on that:\n{said}"
    );
    assert!(
        said.contains(IN_FRONT),
        "the refusal does not name the window the runner listed:\n{said}"
    );
}

/// The iOS teardown, in the process `bring_up_in` started: nothing is
/// recorded on the port, and something answers `/health` on it.
fn the_teardown() {
    let (listener, port) = a_listener();
    std::thread::spawn(move || answer_as_a_runner(&listener, "{}", || true));
    println!("host-port={port}");
    let result = smix_capsule::runner::down(port);
    println!("teardown ended: {result:?}");
}

#[test]
fn a_port_that_still_answers_after_an_ios_teardown_fails_it() {
    if std::env::var(CASE).is_ok() {
        return the_teardown();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    // nothing on PATH: which processes listen on this machine is not asked
    let nowhere = root.display().to_string();
    let said = bring_up_in(
        root,
        "a_port_that_still_answers_after_an_ios_teardown_fails_it",
        "teardown",
        &[("PATH", &nowhere)],
    );
    let port = the_port_said(&said);
    assert!(
        said.contains(&format!(
            "teardown ended: Err(Failed(\"port {port} still answers /health after teardown"
        )),
        "port {port} answered /health when the teardown read it, and the teardown did \
         not fail on that:\n{said}"
    );
}

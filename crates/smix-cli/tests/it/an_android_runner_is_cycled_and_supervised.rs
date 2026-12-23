//! `runner cycle` and `runner supervise` on an Android device: a runner that
//! was not stopped is not started again, and one on a phone whose
//! registration was removed is neither asked nor restarted.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_phone_unregistered_while_a_command_runs::{ANDROID, OWNER, Running, host, unregister};
use super::a_scope_is_taken_in_turn::text;
use super::host_state_is_read_back::a_process_that_has_ended;
use super::plain_runner::{Answer, runner_that};
use super::runner_down_two_live_rows::StandIn;
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource, set_holder};

const EMULATOR: &str = "emulator-6600";

fn recorded(host: &Host, serial: &str, port: u16) {
    let leases = LeaseDir::at(host.machine.join("leases"));
    let gone = a_process_that_has_ended();
    let row = Resource::AndroidRunner {
        port,
        serial: serial.into(),
        proc: gone.clone(),
        bundle: Some("dev.fixture".into()),
    };
    add_resource(&leases, serial, Resource::Booted { by_us: true }).expect("record a boot");
    add_resource(&leases, serial, row).expect("record a runner");
    set_holder(&leases, serial, gone).expect("an ended holder");
}

/// What adb was asked that starts or stops a runner.
fn acts(host: &Host) -> Vec<String> {
    let act = |l: &String| {
        ["force-stop", " install", "am instrument", "forward tcp"]
            .iter()
            .any(|w| l.contains(w))
    };
    host.asked().into_iter().filter(act).collect()
}

#[test]
fn a_runner_that_was_not_stopped_is_not_started_again() {
    let host = Host::with_adb(
        "android-cycle",
        &format!(
            "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
             *force-stop*) echo 'error: closed' >&2; exit 1;;"
        ),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_991);
    let out = host.run(&["runner", "cycle", "--device", EMULATOR]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = text(&out);
    assert!(said.contains("was not stopped (am force-stop"), "{said}");
    let acts = acts(&host);
    assert!(acts.iter().any(|l| l.contains("force-stop")), "{acts:?}");
    assert!(
        !acts
            .iter()
            .any(|l| l.contains(" install") || l.contains("am instrument")),
        "{acts:?}"
    );
}

#[test]
fn an_xcode_project_is_no_part_of_an_android_runner() {
    let listed = format!(
        "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n*) exit 1;;"
    );
    let host = Host::with_adb("android-project", &listed);
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_992);
    for verb in ["cycle", "supervise"] {
        let project = ["--runner-project", "/made-up/SmixRunner.xcodeproj"];
        let out = host.run(&[&["runner", verb, "--device", EMULATOR][..], &project].concat());
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(
            text(&out).contains("does not take --runner-project"),
            "{}",
            text(&out)
        );
        assert_eq!(acts(&host), [""; 0], "runner {verb}");
    }
}

/// The variable names the iOS runner's project for every command: it is no
/// flag typed for this one, which goes on to stop the runner.
#[test]
fn an_exported_xcode_project_does_not_refuse_an_android_runner() {
    let host = Host::with_adb(
        "android-project-env",
        &format!(
            "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
             *force-stop*) echo 'error: closed' >&2; exit 1;;"
        ),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_993);
    let mut command = host.command(&["runner", "cycle", "--device", EMULATOR]);
    command.env("SMIX_RUNNER_PROJECT", "/made-up/SmixRunner.xcodeproj");
    let said = text(&command.output().expect("smix runs"));
    assert!(said.contains("was not stopped (am force-stop"), "{said}");
}

/// While this command stops the runner another takes it off the record: what
/// comes up on the device from then on is not this one's to start.
#[test]
fn a_runner_that_changed_while_the_cycle_stopped_it_is_not_started_again() {
    let host = Host::with_adb(
        "android-changed",
        &format!(
            "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
             *force-stop*) rm \"$SMIX_MACHINE_DIR/leases/{EMULATOR}.json\"; exit 0;;"
        ),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_995);
    let out = host.run(&["runner", "cycle", "--device", EMULATOR]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("no runner is recorded on emulator-6600 any more"),
        "{said}"
    );
    assert!(said.contains("started nothing"), "{said}");
    let acts = acts(&host);
    assert_eq!(acts.len(), 1, "{acts:?}");
    assert!(acts[0].contains("force-stop"), "{acts:?}");
}

/// `emulator-6602`'s runner on `port`, while the returned process lives.
fn another_s_runner(host: &Host, port: u16) -> StandIn {
    let other = StandIn::called("instrument-other", &host.machine);
    let row = Resource::AndroidRunner {
        port,
        serial: "emulator-6602".into(),
        proc: other.proc.clone(),
        bundle: None,
    };
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, "emulator-6602", row).expect("record another's");
    other
}

/// adb gives a port to one device: a runner is not brought up on another's.
#[test]
fn a_runner_does_not_come_up_on_a_port_another_device_s_is_on() {
    let host = Host::with_adb(
        "android-up-port-shared",
        &format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;"),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, EMULATOR, Resource::Booted { by_us: true }).expect("record a boot");
    let _other = another_s_runner(&host, 22_998);
    let mut command = host.command(&[
        "runner",
        "up",
        "--device",
        EMULATOR,
        "--app",
        "a.b",
        "--runner-port",
        "22998",
    ]);
    // names the iOS runner's project, and refuses no Android one
    command.env("SMIX_RUNNER_PROJECT", "/made-up/SmixRunner.xcodeproj");
    let out = command.output().expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("port 22998 is recorded for emulator-6602's runner"),
        "{said}"
    );
    let acts = acts(&host);
    assert!(!acts.iter().any(|l| l.contains("forward")), "{acts:?}");
}

/// Two emulators that share the default port: the one whose runner died is
/// not cycled over the other's.
#[test]
fn a_port_another_android_device_s_runner_is_on_is_not_cycled() {
    let host = Host::with_adb(
        "android-port-shared",
        &format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;"),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_994);
    let _other = another_s_runner(&host, 22_994);
    let out = host.run(&["runner", "cycle", "--device", EMULATOR]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains("emulator-6602's runner"),
        "{}",
        text(&out)
    );
    assert_eq!(acts(&host), [""; 0]);
}

fn a_supervised_phone(tag: &str) -> Host {
    let host = host(tag, ANDROID, "physical-android", "");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    host
}

/// Its supervisor ended for want of the registration, and adb was asked for
/// nothing since `before`.
fn ended_unregistered(host: &Host, supervisor: &mut Running, port: u16, before: &[String]) {
    let (code, said) = supervisor.ended();
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(OWNER), "{said}");
    assert!(
        said.contains(&format!("its runner on port {port}")),
        "{said}"
    );
    assert!(!said.contains("RunnerCycled"), "{said}");
    assert_eq!(host.asked(), before, "{said}");
}

#[test]
fn a_supervisor_of_a_phone_unregistered_between_two_looks_ends() {
    let host = a_supervised_phone("android-unregistered");
    let (port, asked) = runner_that(|_, _, _| Answer::new("200 OK", r#"{"ok":true}"#));
    recorded(&host, ANDROID, port);
    let mut supervisor = Running::start(&host, &["runner", "supervise", "--device", ANDROID]);
    supervisor.until("no look at the port", |_| !asked.targets().is_empty());
    unregister(&host.machine);
    let (before, looks) = (host.asked(), asked.targets().len());
    ended_unregistered(&host, &mut supervisor, port, &before);
    assert_eq!(asked.targets().len(), looks, "the runner was asked again");
}

/// The third look in a row that fails asks for a restart, and the
/// registration goes while that look is being answered.
#[test]
fn a_restart_due_on_a_phone_unregistered_by_then_is_not_made() {
    let host = a_supervised_phone("android-unregistered-restart");
    let machine = host.machine.to_path_buf();
    let (port, asked) = runner_that(move |_, _, earlier| {
        if earlier == 2 {
            unregister(&machine);
        }
        Answer::new("503 X", r#"{"ok":false}"#)
    });
    recorded(&host, ANDROID, port);
    let mut supervisor = Running::start(&host, &["runner", "supervise", "--device", ANDROID]);
    supervisor.until("no first look", |_| !asked.targets().is_empty());
    let before = host.asked();
    ended_unregistered(&host, &mut supervisor, port, &before);
    assert_eq!(asked.targets().len(), 3);
}

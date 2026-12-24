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
    assert!(said.contains("emulator-6600 was stopped"), "{said}");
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
        &format!(
            "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; echo 'emulator-6602\tdevice'; exit 0;;"
        ),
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
        &format!(
            "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; echo 'emulator-6602\tdevice'; exit 0;;"
        ),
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

/// `emulator-6602`'s runner on `port` is recorded when adb is asked for
/// `act`, and not before.
fn another_s_runner_during(host: &Host, port: u16, act: &str) -> StandIn {
    let other = another_s_runner(host, port);
    let row = host.machine.join("leases/emulator-6602.json");
    let later = host.machine.join("later.json");
    std::fs::rename(&row, &later).expect("keep its ledger back");
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; echo 'emulator-6602\tdevice'; exit 0;;\n\
         *{act}*) mv '{}' '{}'; echo Success; exit 0;;",
        later.display(),
        row.display()
    ));
    other
}

/// The install takes long enough for another device's runner to come up on
/// the port that was free before it.
#[test]
fn a_port_another_device_took_during_the_install_is_not_forwarded() {
    let host = Host::new("android-up-port-taken");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    let apk = host
        .dir
        .path()
        .join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, EMULATOR, Resource::Booted { by_us: true }).expect("record a boot");
    let _other = another_s_runner_during(&host, 22_989, "\\ install\\ ");
    let line = ["runner", "up", "--device", EMULATOR, "--app", "a.b"];
    let out = host.run(&[&line[..], &["--runner-port", "22989"]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("port 22989 is recorded for emulator-6602's runner"),
        "{said}"
    );
    let acts = acts(&host);
    assert!(acts.iter().any(|l| l.contains(" install")), "{acts:?}");
    assert!(!acts.iter().any(|l| l.contains("forward tcp")), "{acts:?}");
}

/// The runner of another smix that answered there was stopped for this one.
#[test]
fn a_port_taken_after_the_old_runner_was_stopped_says_that_it_was() {
    let host = Host::new("android-up-replaced-port-taken");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    let apk = host
        .dir
        .path()
        .join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, EMULATOR, Resource::Booted { by_us: true }).expect("record a boot");
    let (port, _) =
        runner_that(|_, _, _| Answer::new("200 OK", r#"{"ok":true,"runnerVersion":"1.0.0"}"#));
    let _other = another_s_runner_during(&host, port, "\\ install\\ ");
    let port = port.to_string();
    let line = ["runner", "up", "--device", EMULATOR, "--app", "a.b"];
    let out = host.run(&[&line[..], &["--runner-port", &port]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("The runner that was on emulator-6600 is stopped"),
        "{said}"
    );
    let acts = acts(&host);
    assert!(acts[0].contains("force-stop"), "{acts:?}");
    assert!(!acts.iter().any(|l| l.contains("forward tcp")), "{acts:?}");
}

/// One damaged ledger of a device that has nothing to do with this one is
/// said, and the runner comes up.
#[test]
fn a_ledger_that_does_not_read_does_not_stop_a_runner_of_another_device() {
    let host = Host::with_adb(
        "android-up-unread",
        &format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;"),
    );
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    let apk = host
        .dir
        .path()
        .join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let leases = LeaseDir::at(host.machine.join("leases"));
    add_resource(&leases, EMULATOR, Resource::Booted { by_us: true }).expect("record a boot");
    std::fs::write(host.machine.join("leases/emulator-6602.json"), "{").expect("damage one");
    let line = ["runner", "up", "--device", EMULATOR, "--app", "a.b"];
    let mut command = host.command(&[&line[..], &["--runner-port", "22988"]].concat());
    command.env("SMIX_RUNNER_UP_TIMEOUT_SECS", "1");
    let said = text(&command.output().expect("smix runs"));
    let named = said.matches("the ledger of emulator-6602 could not be read");
    assert_eq!(named.count(), 1, "{said}");
    let acts = acts(&host);
    assert!(acts.iter().any(|l| l.contains("forward tcp")), "{said}");
}

/// The port is another's by the time the runner has been stopped: the
/// refusal says that it was.
#[test]
fn a_cycle_refused_after_the_stop_says_the_runner_was_stopped() {
    let host = Host::new("android-cycle-port-taken");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    recorded(&host, EMULATOR, 22_987);
    let _other = another_s_runner_during(&host, 22_987, "force-stop");
    let out = host.run(&["runner", "cycle", "--device", EMULATOR]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let stopped = said
        .find("the runner on emulator-6600 was stopped, and port 22987")
        .unwrap_or_else(|| panic!("{said}"));
    let why = said.find("emulator-6602's runner").expect("whose port");
    assert!(stopped < why, "{said}");
    assert!(said.contains("it was not started again"), "{said}");
    assert!(!said.contains("nothing was cycled"), "{said}");
    assert!(!said.contains("smix runner down"), "{said}");
    let acts = acts(&host);
    assert_eq!(acts.len(), 1, "{acts:?}");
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

/// The ledger changes while the runner is being stopped. The rest of the
/// close is refused, and what was done by then is said.
#[test]
fn a_reconcile_refused_after_the_stop_says_that_the_runner_was_stopped() {
    let host = Host::new("android-reconcile-stopped");
    let leases = LeaseDir::at(host.machine.join("leases"));
    let row = Resource::AndroidRunner {
        port: 22_986,
        serial: EMULATOR.into(),
        proc: a_process_that_has_ended(),
        bundle: None,
    };
    add_resource(&leases, EMULATOR, row).expect("record a runner");
    set_holder(&leases, EMULATOR, a_process_that_has_ended()).expect("its holder");
    let ledger = host.machine.join(format!("leases/{EMULATOR}.json"));
    let later = host.machine.join("later.json");
    let mut changed = smix_lease::store::read(&leases, EMULATOR)
        .expect("read")
        .expect("a ledger");
    changed.heartbeat_at = "2026-01-01T00:00:00Z".into();
    let changed = serde_json::to_string(&changed).expect("JSON");
    std::fs::write(&later, changed).expect("the ledger as it is after the stop");
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
         *force-stop*) mv '{}' '{}'; exit 0;;",
        later.display(),
        ledger.display()
    ));
    let out = host.run(&["lease", "reconcile", "--device", EMULATOR]);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(!later.exists(), "nothing was stopped: {said}");
    assert!(
        said.contains("the runner on emulator-6600 was stopped, and "),
        "{said}"
    );
    assert!(said.contains("heartbeat changed during cleanup"), "{said}");
}

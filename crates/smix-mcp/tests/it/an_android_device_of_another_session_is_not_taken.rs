//! Another session holds the emulator, or its emulator holds the port. The
//! other session is a process of its own, and adb is a stand-in that keeps a
//! list of forwards as adb does: whoever forwards a port last has it.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::plain_runner::{Answer, Asked, runner};
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, add_resource, record_boot, set_holder};
use std::path::Path;
use tempfile::TempDir;

pub(super) const OURS: &str = "emulator-6600";
const THEIRS: &str = "emulator-6602";

/// An adb that lists both emulators and takes a forward over, for an SDK in
/// `machine`. It writes down what it was asked.
pub(super) fn adb(machine: &Path, forwarded: &str) {
    let tools = machine.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    std::fs::write(machine.join("forwards"), forwarded).expect("the forwards");
    let script = format!(
        "#!/bin/sh\n\
         cd '{dir}'\n\
         echo \"$*\" >> asked\n\
         case \"$*\" in\n\
         version) ;;\n\
         devices*) [ -e slow ] && sleep 4; echo listed >> asked; printf 'List of devices attached\\n{OURS} device\\n{THEIRS} device\\n' ;;\n\
         'forward --list'|'-s {OURS} forward --list') cat forwards ;;\n\
         '-s {OURS} forward --remove '*) : > forwards ;;\n\
         '-s {OURS} forward tcp:'*) echo \"$2 $4 $5\" > forwards ;;\n\
         *'pm clear '*) echo Success ;;\n\
         *resolve-activity*) for app; do :; done; echo \"$app/.Main\" ;;\n\
         *'am start'*) printf 'Status: ok\\nTotalTime: 100\\nComplete\\n' ;;\n\
         *force-stop*|*install*) ;;\n\
         *) exit 1 ;;\n\
         esac\n",
        dir = machine.display()
    );
    let adb = tools.join("adb");
    std::fs::write(&adb, script).expect("the stand-in adb");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&adb, runs).expect("runs");
}

/// The runner on `port` as `smix runner up` leaves it recorded for
/// `serial`: its host side runs, and who brought it up has exited.
pub(super) fn brought_up_on(serial: &str, machine: &Path, leases: &LeaseDir, port: u16) -> StandIn {
    let host_side = StandIn::called("adb-shell", machine);
    let runner = smix_lease::Resource::AndroidRunner {
        port,
        serial: serial.into(),
        proc: host_side.proc.clone(),
        bundle: None,
    };
    add_resource(leases, serial, runner).expect("record the runner");
    let exited = StandIn::called("runner-up", machine);
    set_holder(leases, serial, exited.proc.clone()).expect("record the holder");
    host_side
}

/// [`brought_up_on`] this emulator.
pub(super) fn brought_up(machine: &Path, leases: &LeaseDir, port: u16) -> StandIn {
    brought_up_on(OURS, machine, leases, port)
}

/// A runner answering on a port, and a machine directory with a built APK in
/// it, so that a bring-up that is not refused goes on to forward the port.
pub(super) fn machine(version: &str) -> (u16, Asked, TempDir, LeaseDir) {
    let health = json!({"ok": true, "runnerVersion": version}).to_string();
    let (port, asked) = runner(
        &[("/health", Answer::new("200 OK", health))],
        Answer::new("404 Not Found", ""),
    );
    let machine = tempfile::tempdir().expect("test machine directory");
    let built = machine
        .path()
        .join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&built).expect("a build directory");
    std::fs::write(built.join("app-debug-androidTest.apk"), "").expect("an APK");
    let leases = LeaseDir::at(machine.path().join("leases"));
    record_boot(&leases, OURS, true).expect("record the boot");
    (port, asked, machine, leases)
}

pub(super) fn serve(machine: &Path, udid: Option<&str>, port: u16) -> Server {
    serve_idling(machine, udid, port, "off")
}

/// [`serve`], giving a quiet device back after `limit`.
pub(super) fn serve_idling(machine: &Path, udid: Option<&str>, port: u16, limit: &str) -> Server {
    let stderr = std::fs::File::create(machine.join("stderr")).expect("capture stderr");
    let mut command = Server::command();
    command
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("ANDROID_HOME", machine.join("sdk"))
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", machine)
        .env("SMIX_MACHINE_DIR", machine)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "1")
        .current_dir(machine)
        .env("SMIX_MCP_IDLE_RELEASE", limit)
        .stderr(stderr);
    if let Some(udid) = udid {
        command.env("SMIX_UDID", udid);
    }
    let mut server = Server::from_command(&mut command);
    server.initialize();
    server
}

#[test]
fn smix_use_of_an_emulator_another_session_holds_names_that_session() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    let session = StandIn::called("other-session", machine.path());
    set_holder(&leases, OURS, session.proc.clone()).expect("record the holder");
    let mut server = serve(machine.path(), Some(OURS), port);
    let use_it = json!({"udid": OURS, "bundleId": "com.example.app"});
    let (reply, _) = tool(&mut server, 2, "smix_use", use_it);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains(&session.proc.pid.to_string()), "{reply}");
    assert!(
        said.contains("is being driven by another process"),
        "{reply}"
    );
    assert!(session.runs());
}

#[test]
fn smix_use_leaves_a_port_that_reaches_another_session_s_emulator() {
    let (port, _runner, machine, leases) = machine("9.0.0");
    let theirs = format!("{THEIRS} tcp:{port} tcp:28080\n");
    adb(machine.path(), &theirs);
    let session = StandIn::called("other-session", machine.path());
    let row = smix_lease::Resource::AndroidRunner {
        port,
        serial: THEIRS.into(),
        proc: session.proc.clone(),
        bundle: None,
    };
    add_resource(&leases, THEIRS, row).expect("record the runner");
    set_holder(&leases, THEIRS, session.proc.clone()).expect("record the holder");
    let mut server = serve(machine.path(), None, port);
    let use_it = json!({"udid": OURS, "bundleId": "com.example.app", "port": port});
    let (reply, _) = tool(&mut server, 2, "smix_use", use_it);

    let read = |name: &str| std::fs::read_to_string(machine.path().join(name)).expect(name);
    assert_eq!(read("forwards"), theirs, "the port was taken: {reply}");
    assert_eq!(read("asked"), "version\nforward --list\n");
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains(&format!("port {port} reaches {THEIRS}")),
        "{reply}"
    );
    assert!(said.ends_with("give smix_use another `port`"), "{reply}");
}

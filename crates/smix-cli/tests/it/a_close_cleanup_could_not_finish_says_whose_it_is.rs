//! `cleanup --orphans` that could not put a setting back, could not stop
//! an emulator, or could not tell whether a device runs says whose failure
//! the first of them is, from the error's type.
//!
//! Each row has a machine directory of its own and an `adb` of its own on
//! an SDK path the test owns; no device is behind any of it. The emulator
//! serial is one no emulator takes.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{executable, host_tools};
use super::host_state_is_read_back::a_process_that_has_ended;
use serde_json::Value;
use smix_lease::Resource;
use smix_lease::environment::EnvChange;
use smix_lease::store::LeaseDir;

const EMULATOR: &str = "emulator-5998";

/// What the ledger holds for [`EMULATOR`] before the cleanup.
#[derive(Clone, Copy)]
enum Left {
    /// A setting changed by a run that has ended.
    Setting(&'static str, &'static str),
    /// An emulator smix booted, idle, nobody holding it.
    Booted,
    /// The same, with a route from the device back to this machine.
    BootedWithRoute,
}

/// One origin: what the ledger holds, how this `adb` answers, whose failure
/// the result says it is, and the sentence stderr says it in.
struct Row {
    name: &'static str,
    left: Left,
    /// Shell arms put ahead of the default ones; `None` is an adb that
    /// cannot be started at all.
    adb: Option<&'static str>,
    cause: &'static str,
    said: &'static str,
}

/// The settings row's sentence as the cleanup prints the failed close.
fn put_back_line(setting: &str, sentence: &str) -> String {
    format!(
        "could not put back {EMULATOR}'s settings: {EMULATOR}: {setting} left changed by a run \
         that has ended: Some(Failed({sentence:?}))"
    )
}

const ROWS: &[Row] = &[
    Row {
        name: "a setting adb refused to set",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') \
             echo 'cmd: Failure calling service uimode' >&2; exit 1;;",
        ),
        cause: "unknown",
        said: "appearance not put back to \"no\": `cmd uimode night no` answered cmd: Failure calling service uimode",
    },
    Row {
        name: "a setting the device reads back as another value",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') ;;\n\
             '-s emulator-5998 shell cmd uimode night') echo 'Night mode: yes';;",
        ),
        cause: "device",
        said: "appearance not put back to \"no\": appearance was set to \"no\" and reads back \"yes\"",
    },
    Row {
        name: "a setting whose read-back answer smix could not read",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') ;;\n\
             '-s emulator-5998 shell cmd uimode night') echo 'nothing like a mode';;",
        ),
        cause: "smix",
        said: "appearance not put back to \"no\": appearance was set to \"no\" and could not be read back: appearance: could not read \"nothing like a mode\"",
    },
    Row {
        name: "a setting this smix has no command for",
        left: Left::Setting("made-up-setting", "x"),
        adb: Some(""),
        cause: "host",
        said: "made-up-setting not put back to \"x\": unknown Android environment setting \"made-up-setting\"",
    },
    Row {
        name: "the emulator list when adb cannot be started",
        left: Left::Setting("appearance", "no"),
        adb: None,
        cause: "host",
        said: "could not put back emulator-5998's settings: whether emulator-5998 is running was \
               not read: adb could not list its devices: adb at ",
    },
    Row {
        name: "the emulator list adb exited in failure for",
        left: Left::Setting("appearance", "no"),
        adb: Some("'devices -l') echo 'adb: daemon not running' >&2; exit 1;;"),
        cause: "unknown",
        said: "could not put back emulator-5998's settings: whether emulator-5998 is running was \
               not read: adb could not list its devices: adb devices -l exited 1: adb: daemon not running",
    },
    Row {
        name: "an emulator adb refused to kill",
        left: Left::Booted,
        adb: Some("'-s emulator-5998 emu kill') echo 'KO: denied' >&2; exit 1;;"),
        cause: "unknown",
        said: "adb -s emulator-5998 emu kill failed: KO: denied",
    },
    Row {
        name: "an inventory smix could not read before the kill",
        left: Left::Booted,
        adb: Some("devices) echo 'nothing like a list';;"),
        cause: "smix",
        said: "whether emulator-5998 is running is unknown: adb devices returned malformed output: \
               adb inventory is missing its device list header",
    },
    Row {
        name: "an inventory adb exited in failure for before the kill",
        left: Left::Booted,
        adb: Some("devices) echo 'adb: daemon not running' >&2; exit 1;;"),
        cause: "unknown",
        said: "whether emulator-5998 is running is unknown: `adb devices` exited exit status: 1: \
               adb: daemon not running",
    },
    Row {
        name: "a route adb refused to remove",
        left: Left::BootedWithRoute,
        adb: Some(
            "'-s emulator-5998 reverse --remove tcp:8081') \
             echo \"error: listener 'tcp:8081' not found\" >&2; exit 1;;",
        ),
        cause: "unknown",
        said: "adb -s emulator-5998 reverse --remove tcp:8081 failed: error: listener 'tcp:8081' not found",
    },
];

/// An adb that lists [`EMULATOR`] ready until it is killed, with `arms`
/// first; `None` writes a file that cannot be started.
fn adb(path: &std::path::Path, arms: Option<&str>) {
    let Some(arms) = arms else {
        // a file without the mode to run, which the kernel refuses to start
        std::fs::remove_file(path).expect("remove the adb written before");
        std::fs::write(path, "not a program\n").expect("write");
        return;
    };
    executable(
        path,
        &format!(
            "#!/bin/sh\n\
             here=$(dirname \"$0\")\n\
             case \"$*\" in\n\
             {arms}\n\
             version) ;;\n\
             'devices -l') echo 'List of devices attached'\n\
             echo '{EMULATOR}          device product:sdk model:sdk device:emu64a transport_id:1';;\n\
             devices) echo 'List of devices attached'\n\
             [ -e \"$here/killed\" ] || echo '{EMULATOR}\tdevice';;\n\
             '-s {EMULATOR} emu kill') : > \"$here/killed\";;\n\
             '-s {EMULATOR} reverse --remove tcp:8081') ;;\n\
             *) echo \"this adb was not expected to be asked: $*\" >&2; exit 64;;\n\
             esac\n"
        ),
    );
}

fn leave(leases: &LeaseDir, left: Left) {
    match left {
        Left::Setting(setting, before) => {
            let change = EnvChange {
                setting: setting.into(),
                before: before.into(),
                app: None,
            };
            smix_lease::environment::record(leases, EMULATOR, change).expect("record");
        }
        Left::Booted | Left::BootedWithRoute => {
            smix_lease::store::add_resource(leases, EMULATOR, Resource::Booted { by_us: true })
                .expect("record the boot");
            if matches!(left, Left::BootedWithRoute) {
                let route = Resource::ReversePort {
                    device_port: 8081,
                    host_port: 8081,
                    serial: EMULATOR.into(),
                };
                smix_lease::store::add_resource(leases, EMULATOR, route).expect("record");
            }
        }
    }
    smix_lease::store::set_holder(leases, EMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    // idle for an hour, past the one second the command is given
    let mut lease = smix_lease::store::read(leases, EMULATOR)
        .expect("the ledger reads")
        .expect("the ledger is there");
    lease.heartbeat_at = "2026-01-01T00:00:00+00:00".into();
    smix_lease::store::write(leases, &lease).expect("write the ledger");
}

/// What `row` printed that it should not have; nothing when all holds.
fn drive(row: &Row) -> Vec<String> {
    let m = machine("close-whose");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    adb(&sdk.join("platform-tools").join("adb"), row.adb);
    leave(&LeaseDir::at(m.join("leases")), row.left);
    let mut c = smix(&m, &["cleanup", "--orphans", "--json"]);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_SIMS_JSON")
        .env_remove("SMIX_OWNER")
        .env("SMIX_IDLE_DEVICE_SECS", "1")
        .env("HOME", &*m)
        .current_dir(bin.path());
    let out = c.output().expect("smix runs");
    let all = text(&out);
    assert_eq!(out.status.code(), Some(1), "{}: {all}", row.name);
    let result: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{}: stdout is not one JSON object ({e}): {all}", row.name));
    assert_eq!(result["ok"], false, "{}: {result}", row.name);
    assert_eq!(
        result["why"], "1 thing(s) could not be closed or put back; each is said above",
        "{}: {result}",
        row.name
    );
    let line = match row.left {
        Left::Setting(..) if row.said.starts_with("could not") => row.said.to_string(),
        Left::Setting(setting, _) => put_back_line(setting, row.said),
        Left::Booted | Left::BootedWithRoute => row.said.to_string(),
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut wrong = Vec::new();
    if !stderr.contains(&line) {
        wrong.push(format!(
            "{}: the sentence is not on stderr: {line}\n{stderr}",
            row.name
        ));
    }
    if result["cause"] != row.cause {
        wrong.push(format!(
            "{}: cause {} is not {}",
            row.name, result["cause"], row.cause
        ));
    }
    wrong
}

#[test]
fn a_close_cleanup_could_not_finish_says_whose_it_is() {
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in ROWS {
        wrong.extend(drive(row));
        driven += 1;
    }
    assert_eq!((driven, ROWS.len()), (10, 10));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

//! The driver of the close cleanup rows: a machine directory of its own
//! for each row and an `adb` of its own on an SDK path the test owns; no
//! device is behind any of it. The emulator serial is one no emulator takes.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{executable, host_tools};
use super::host_state_is_read_back::a_process_that_has_ended;
use serde_json::Value;
use smix_lease::Resource;
use smix_lease::environment::EnvChange;
use smix_lease::store::LeaseDir;
use std::process::Output;

pub(super) const EMULATOR: &str = "emulator-5998";

/// What the ledger holds for [`EMULATOR`] before the cleanup.
#[derive(Clone, Copy)]
pub(super) enum Left {
    /// A setting changed by a run that has ended.
    Setting(&'static str, &'static str),
    /// An emulator smix booted, idle, nobody holding it.
    Booted,
    /// The same, with a route from the device back to this machine.
    BootedWithRoute,
    /// The same, with a row of a kind this smix does not know.
    BootedWithFutureRow,
}

/// One origin: what the ledger holds, how this `adb` answers, whose failure
/// the result says it is, and the sentence stderr says it in.
pub(super) struct Row {
    pub(super) name: &'static str,
    pub(super) left: Left,
    /// Shell arms put ahead of the default ones; `None` is an adb that
    /// cannot be started at all.
    pub(super) adb: Option<&'static str>,
    pub(super) cause: &'static str,
    /// The sentence; `{adb}` stands for the path of this row's adb.
    pub(super) said: &'static str,
}

/// The settings row's sentence as the cleanup prints the failed close.
pub(super) fn put_back_line(setting: &str, sentence: &str) -> String {
    format!(
        "could not put back {EMULATOR}'s settings: {EMULATOR}: {setting} left changed by a run \
         that has ended: Some(Failed({sentence:?}))"
    )
}

/// An adb that lists [`EMULATOR`] ready until it is killed, with `arms`
/// first; `None` writes a file that cannot be started.
pub(super) fn adb(path: &std::path::Path, arms: Option<&str>) {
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

/// Records `left` for [`EMULATOR`], every row `owner`'s when one is given.
pub(super) fn leave(leases: &LeaseDir, left: Left, owner: Option<&str>) {
    match left {
        Left::Setting(setting, before) => {
            let change = EnvChange {
                setting: setting.into(),
                before: before.into(),
                app: None,
            };
            smix_lease::environment::record(leases, EMULATOR, change).expect("record");
        }
        Left::Booted | Left::BootedWithRoute | Left::BootedWithFutureRow => {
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
    for kind in owner.map_or(&[][..], |_| &["booted", "reversePort"][..]) {
        let at = "2026-01-01T00:00:00+00:00";
        let owner = owner.expect("only asked with an owner");
        smix_lease::owners::note(leases, EMULATOR, kind, owner, at).expect("note the owner");
    }
    smix_lease::store::set_holder(leases, EMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    // idle for an hour, past the one second the command is given
    let mut lease = smix_lease::store::read(leases, EMULATOR)
        .expect("the ledger reads")
        .expect("the ledger is there");
    lease.heartbeat_at = "2026-01-01T00:00:00+00:00".into();
    if matches!(left, Left::BootedWithFutureRow) {
        let row = serde_json::json!({ "kind": "somethingFromTheFuture", "since": "v99" });
        lease.resources.push(smix_lease::Row::Unnamed(row));
    }
    smix_lease::store::write(leases, &lease).expect("write the ledger");
}

/// `args` run against a machine set up for `row`, with the path of its adb.
fn run(row: &Row, args: &[&str], owner: Option<&str>) -> (Output, String) {
    let m = machine("close-whose");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    let adb_path = sdk.join("platform-tools").join("adb");
    adb(&adb_path, row.adb);
    leave(&LeaseDir::at(m.join("leases")), row.left, owner);
    let mut c = smix(&m, args);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_SIMS_JSON")
        .env_remove("SMIX_OWNER")
        .env("SMIX_IDLE_DEVICE_SECS", "1")
        .env("HOME", &*m)
        .current_dir(bin.path());
    (
        c.output().expect("smix runs"),
        adb_path.display().to_string(),
    )
}

/// What `row` printed that it should not have under `args` with `--json`,
/// whose answer holds `sentence` under `key`; nothing when all holds. The
/// close's own sentence is read from the same command in text, where
/// `cleanup --owner` prints it.
pub(super) fn drive(row: &Row, args: &[&str], (key, sentence): (&str, &str)) -> Vec<String> {
    let owner = args
        .iter()
        .position(|a| *a == "--owner")
        .map(|i| args[i + 1]);
    let json: Vec<&str> = args.iter().copied().chain(["--json"]).collect();
    let (out, adb_path) = run(row, &json, owner);
    let all = text(&out);
    assert_eq!(out.status.code(), Some(1), "{}: {all}", row.name);
    let result: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{}: stdout is not one JSON object ({e}): {all}", row.name));
    assert_eq!(result["ok"], false, "{}: {result}", row.name);
    let said = row.said.replace("{adb}", &adb_path);
    // the close's line as the json run names its adb
    let json_line = format!(
        "{EMULATOR}: did not close {} — {said}",
        kind_closed(row.left)
    );
    let (line, all) = match (owner, row.left) {
        (Some(_), _) => {
            let (out, adb_path) = run(row, args, owner);
            let said = row.said.replace("{adb}", &adb_path);
            let kind = kind_closed(row.left);
            (
                format!("{EMULATOR}: did not close {kind} — {said}"),
                text(&out),
            )
        }
        (None, Left::Setting(..)) if said.starts_with("could not") => (said, all),
        (None, Left::Setting(setting, _)) => (put_back_line(setting, &said), all),
        (None, _) => (said, all),
    };
    let mut wrong = Vec::new();
    if owner.is_some() {
        // with --json the close's line is not printed; it is the step's words
        let step = serde_json::json!([{
            "step": kind_closed(row.left), "cause": row.cause, "message": json_line,
        }]);
        if result["steps"] != step {
            wrong.push(format!(
                "{}: steps {} is not {step}",
                row.name, result["steps"]
            ));
        }
    }
    if !all.contains(&line) {
        wrong.push(format!(
            "{}: the sentence is not said: {line}\n{all}",
            row.name
        ));
    }
    if result[key] != sentence {
        wrong.push(format!(
            "{}: {key} {} is not {sentence:?}",
            row.name, result[key]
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

/// The kind `cleanup --owner` names the close of the row that fails first.
fn kind_closed(left: Left) -> &'static str {
    match left {
        Left::Setting(..) => "environment",
        Left::Booted | Left::BootedWithFutureRow => "booted",
        Left::BootedWithRoute => "reversePort",
    }
}

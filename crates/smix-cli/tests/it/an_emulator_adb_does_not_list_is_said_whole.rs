//! What each command says while an emulator's process is alive and adb
//! does not carry a command to it, as adb can for some seconds after `sim
//! boot` has returned (once read as a kernel restart; what started it was
//! not read). The stand-in adb answers with what adb answered on a
//! device in that state: `error: device '<serial>' not found` while it
//! lists nothing, `error: device offline` while it lists the serial as
//! `offline`.
//!
//! Each sentence is compared whole: a fragment would still match after
//! the sentence around it had turned back into "not running".

use super::a_boot_is_said_last::boots_then;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::an_emulator_adb_does_not_list::{Away, launcher};
use std::process::{Output, Stdio};

/// adb lists nothing, and every command for the serial is refused as it
/// was on the device.
fn not_found(_: &super::a_device_change_is_read_back::Host, serial: &str) -> String {
    format!(
        "devices*) echo 'List of devices attached'; exit 0;;\n\
         '-s {serial} '*) echo \"error: device '{serial}' not found\" >&2; exit 1;;"
    )
}

/// Every command started at once and each one's output, in the order given:
/// the two that wait for the emulator to return wait side by side.
fn all_at_once(away: &Away, commands: &[Vec<&str>]) -> Vec<Output> {
    let children: Vec<_> = commands
        .iter()
        .map(|args| {
            away.host
                .command(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("smix starts")
        })
        .collect();
    children
        .into_iter()
        .map(|c| c.wait_with_output().expect("smix runs"))
        .collect()
}

#[test]
fn a_live_emulator_adb_does_not_list_is_said_whole_by_each_command() {
    let mut away = Away::new("whole", 5918, not_found);
    launcher(&away.host);
    let (alias, avd, serial, pid) = (&away.alias, &away.avd, &away.serial, away.pid());
    let here = format!(
        "{alias} names the AVD `{avd}`, whose emulator process is running (pid {pid}, started \
         as {serial}) and adb lists no device for it. Whether it is starting, restarting or \
         shutting down was not read. Run the command again once `adb devices` lists it as \
         `device`."
    );
    let cases: Vec<(&str, Vec<&str>, String)> = vec![
        (
            "sim launch",
            vec![
                "sim",
                "launch",
                "--device",
                alias,
                "--app",
                "com.example.app",
            ],
            here.clone(),
        ),
        (
            "sim lock",
            vec!["sim", "lock", "--device", alias],
            here.clone(),
        ),
        (
            "sim shutdown",
            vec!["sim", "shutdown", "--device", alias],
            format!(
                "{alias} names the AVD `{avd}`, whose emulator process is running (pid {pid}) \
                 and adb lists no device for it 30s after smix began waiting. This machine's \
                 ledger has no record that smix started this process, so nothing was ended: \
                 whoever started it stops it."
            ),
        ),
        (
            "sim boot",
            vec!["sim", "boot", "--device", alias],
            format!(
                "{here} smix waited 30s for it and did not start a second emulator for \
                 `{avd}`. `smix sim shutdown --device {alias}` ends one smix started that \
                 stays this way."
            ),
        ),
    ];
    let commands: Vec<Vec<&str>> = cases
        .iter()
        .map(|(_, args, _)| args.iter().copied().chain(["--json"]).collect())
        .collect();
    let outs = all_at_once(&away, &commands);
    let mut said = 0;
    for ((verb, _, sentence), out) in cases.iter().zip(&outs) {
        assert_eq!(out.status.code(), Some(1), "{verb}: {}", text(out));
        let answer = object(out, verb);
        assert_eq!(answer["verb"], *verb, "{answer}");
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(
            answer["message"].as_str(),
            Some(sentence.as_str()),
            "{verb} did not say the whole sentence: {answer}"
        );
        said += 1;
    }
    assert_eq!(said, 4);
    assert!(
        !std::path::Path::new(&away.host.at("started")).exists(),
        "a second emulator was started"
    );
    assert!(away.emulator_runs(), "a command ended the emulator process");
}

/// The rows adb lists in a state other than `device` are read too: the
/// emulator is said to be here as `offline`, never as not running.
#[test]
fn an_emulator_adb_lists_as_offline_is_said_with_that_state() {
    let away = Away::new("offline", 5920, |_, serial| {
        format!(
            "devices*) echo 'List of devices attached'; echo '{serial}\toffline'; exit 0;;\n\
             *\\ shell\\ *|*\\ get-state*) echo 'error: device offline' >&2; exit 1;;"
        )
    });
    let (alias, avd, serial) = (&away.alias, &away.avd, &away.serial);
    let offline = format!(
        "{alias} names the AVD `{avd}`, whose emulator is on this machine and is not \
         answering adb: adb lists {serial} as `offline`, not `device`. Whether it is starting, \
         restarting or shutting down was not read. Run the command again once `adb devices` lists \
         {serial} as `device`."
    );
    let commands = [
        vec![
            "sim",
            "launch",
            "--device",
            alias,
            "--app",
            "com.example.app",
            "--json",
        ],
        vec!["sim", "lock", "--device", alias, "--json"],
    ];
    let mut said = 0;
    for out in all_at_once(&away, &commands) {
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let answer = object(&out, "smix sim --json");
        assert_eq!(answer["cause"], "device", "{answer}");
        assert_eq!(
            answer["message"].as_str(),
            Some(offline.as_str()),
            "{answer}"
        );
        said += 1;
    }
    assert_eq!(said, 2);
}

/// A row that names no AVD and that no process of this AVD claims may be
/// any AVD's: `sim boot` does not wait for it and starts the AVD on its
/// registered port.
#[test]
fn a_boot_beside_an_unnamed_emulator_starts_its_own_without_waiting() {
    let mut away = Away::new("unnamed", 5922, |host, serial| {
        format!(
            "devices*) echo 'List of devices attached'; echo 'emulator-5924\toffline'; \
             if [ -e '{started}' ]; then echo '{serial}\tdevice'; fi; exit 0;;\n\
             '-s emulator-5924 '*) echo 'error: device offline' >&2; exit 1;;\n{}",
            boots_then(&host.at("gone"), ":"),
            started = host.at("started"),
        )
    });
    launcher(&away.host);
    // no process of this AVD is alive: the row on 5924 is nobody's known
    away.emulator.kill().expect("the stand-in is ours");
    away.emulator.wait().expect("the stand-in is ours");
    let out = away.run(&["sim", "boot", "--device", &away.alias, "--json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("waiting up to"),
        "a row that may be any AVD's was waited for: {stderr}"
    );
    assert!(
        std::path::Path::new(&away.host.at("started")).exists(),
        "the AVD was not started: {}",
        text(&out)
    );
    let asked = away.host.asked();
    assert!(
        asked
            .iter()
            .any(|a| a.starts_with(&format!("-s {} ", away.serial))),
        "the boot did not read the registered serial: {asked:?}"
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

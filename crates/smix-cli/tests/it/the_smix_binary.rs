//! The smix binary as every test here starts it.
//!
//! smix asks the adb server on `ANDROID_ADB_SERVER_PORT`, or 5037, which
//! emulators there are, and then dials each listed emulator's console on
//! the port in its serial. A test that left the variable unset heard the
//! machine's own server, which lists the real emulators, and so reached
//! their consoles with the developer's token. Here the variable names a
//! port nobody listens on, `ANDROID_HOME` names an SDK whose adb fails
//! (see `no_adb_sdk`; a test with an adb of its own sets it again), and
//! the device variables of the shell the tests were started from are
//! dropped so no real serial comes in. `PATH` starts with a stand-in
//! `xcrun` (see `xcrun_stand_in`), so no simulator or phone of the
//! machine is listed either. `SMIX_RUNNER_PORT` names a port nobody
//! listens on: a command given no port of its own would otherwise ask
//! 22087 or 28080 of this machine, where another's runner may answer and
//! turn or tap its device. A test of how a port is found removes it, and
//! is listed in `PORT_REMOVED` with the reason its command still reaches
//! no runner of the machine.

use std::process::Command;
use std::sync::OnceLock;

use super::no_adb_sdk::no_adb_sdk;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::xcrun_stand_in::host_path;

/// The port every smix started here asks for an adb server, held for the
/// whole test binary.
pub(crate) fn adb_server() -> &'static str {
    static PORT: OnceLock<NobodyListens> = OnceLock::new();
    PORT.get_or_init(nobody_listens)
}

/// The port a command asks for a runner when its test names none.
fn no_runner() -> &'static str {
    static PORT: OnceLock<NobodyListens> = OnceLock::new();
    PORT.get_or_init(nobody_listens)
}

/// `smix` with no adb server, no adb client, no `xcrun` but the stand-in
/// and no device of the surrounding shell; a test that clears the
/// environment sets `adb_server()`, `no_adb_sdk()` and a `PATH` from
/// `xcrun_stand_in` again.
pub(crate) fn smix() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_smix"));
    command
        .env("ANDROID_ADB_SERVER_PORT", adb_server())
        .env("ANDROID_HOME", no_adb_sdk())
        .env("PATH", host_path())
        .env("SMIX_RUNNER_PORT", no_runner())
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_DEVICE")
        .env_remove("ANDROID_SERIAL");
    command
}

/// Every test command starts here, so one that names no port asks this one.
#[test]
fn a_command_that_names_no_port_asks_a_port_nobody_listens_on() {
    let set = smix()
        .get_envs()
        .find(|(k, _)| *k == "SMIX_RUNNER_PORT")
        .and_then(|(_, v)| v?.to_str()?.parse::<u16>().ok())
        .expect("the port is set");
    assert!(![22087, 28080].contains(&set), "{set}");
    let refused = std::net::TcpStream::connect(("127.0.0.1", set)).expect_err("nobody listens");
    assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
}

const PORT_VARIABLE: &str = "SMIX_RUNNER_PORT";

/// The functions whose commands drop the port `smix()` set, each with why
/// its command still reaches no runner of this machine.
const PORT_REMOVED: &[(&str, &str, &str)] = &[
    (
        "it/a_device_is_resolved_once.rs",
        "smix",
        "the device's port is the one its registration in the test's machine directory names",
    ),
    (
        "it/a_later_look_reads_what_a_command_set.rs",
        "changed_with",
        "a runner is reached through the ledger row the test wrote, for a port it opened",
    ),
    (
        "it/a_recorded_runner_that_does_not_answer_is_said.rs",
        "run",
        "the runner is the ledger row's, on a port nobody listens on",
    ),
    (
        "it/a_released_device_keeps_its_supervisor.rs",
        "a_supervisor_whose_runner_ended_is_ended_by_a_runner_down_after_a_release",
        "`runner down --device` stops what the ledger row the test wrote names",
    ),
    (
        "it/a_runner_failure_says_whose_it_is.rs",
        "smix_on",
        "each failure is a refusal before any runner is asked; a port in the variable would \
         be a port given",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back.rs",
        "said_beside",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back.rs",
        "an_old_capsule_file_is_named_and_is_not_an_active_capsule",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back.rs",
        "a_runner_on_the_port_an_old_capsule_file_names_is_asked_and_left_running",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back.rs",
        "down_given",
        "the test sets the variable itself, to the port it is about",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back_with_no_record.rs",
        "a_recorded_runner_that_still_answers_after_the_down_is_not_exit_0",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back_with_no_record.rs",
        "an_old_file_that_does_not_read_stops_the_down_before_anything_is_stopped",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_runner_or_a_capsule_changed_is_read_back_with_no_record.rs",
        "an_old_file_whose_path_is_not_utf8_is_still_named",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/a_supervisor_acts_for_its_own_device.rs",
        "a_supervisor_that_restarted_its_runner_is_ended_by_a_runner_down_typed_elsewhere",
        "`runner down --device` stops what the ledger row of the test's runner names",
    ),
    (
        "it/read_back_results.rs",
        "result_with_as",
        "a runner is reached through the ledger row the test wrote, for a port it opened",
    ),
    (
        "it/read_back_results.rs",
        "said_as",
        "a runner is reached through the ledger row the test wrote, for a port it opened",
    ),
    (
        "it/runner_down_finds_a_port_forward.rs",
        "down_by_device_stops_a_forward_recorded_with_no_runner",
        "`runner down --device` stops what the ledger row the test wrote names",
    ),
    (
        "it/runner_down_finds_a_port_forward.rs",
        "a_device_with_neither_a_runner_nor_a_forward_keeps_its_sentence",
        "`runner down --device` stops what the ledger row the test wrote names",
    ),
    (
        "it/runner_down_two_live_rows.rs",
        "command",
        "`runner down --device` stops what the ledger rows the test wrote name",
    ),
    (
        "it/runner_down_two_live_rows.rs",
        "a_port_an_old_capsule_file_names_is_asked_though_another_is_recorded_on_it",
        "`capsule down` works on the recorded port and reports a port the variable names",
    ),
    (
        "it/one_name_per_meaning.rs",
        "a_runner_port_of_zero_is_refused_typed_or_exported",
        "the test sets the variable itself, to the port it is about",
    ),
    (
        "it/runner_down_asks_who_holds_it.rs",
        "down_with_neither_a_device_nor_a_port_stops_nothing",
        "the test is that `runner down` with no port of any kind stops nothing",
    ),
];

/// The function a line of `lines` up to `at` belongs to.
fn enclosing_fn(lines: &[&str], at: usize) -> String {
    lines[..=at]
        .iter()
        .rev()
        .find_map(|line| {
            let after = line.split_once("fn ")?.1;
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .expect("a removal inside a function")
}

/// Each removal of the port in `text`, found line by line: its line, its
/// function, and whether the same chain sets the port again.
fn removals_by_line(text: &str) -> Vec<(usize, String, bool)> {
    let removal = format!("env_remove(\"{PORT_VARIABLE}\")");
    let set_again = format!(".env(\"{PORT_VARIABLE}\"");
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(column) = line.find(&removal) else {
            continue;
        };
        let rest = lines[at + 1..].join("\n");
        let chain = format!("{}\n{rest}", &line[column + removal.len()..]);
        let chain = chain
            .split_once(';')
            .map_or(chain.as_str(), |(chain, _)| chain);
        found.push((at + 1, enclosing_fn(&lines, at), chain.contains(&set_again)));
    }
    found
}

/// The removals of the port in `text`, counted from every mention of the
/// variable's name whose call, read backwards over any white space, is
/// `env_remove`.
fn removals_by_name(text: &str) -> usize {
    let quoted = format!("\"{PORT_VARIABLE}\"");
    text.match_indices(&quoted)
        .filter(|(at, _)| text[..*at].trim_end().ends_with("env_remove("))
        .count()
}

/// A command that drops the port `smix()` set asks 22087 or 28080 of this
/// machine unless it is given another, so every removal sets a port again
/// in the same chain or is listed with its reason.
#[test]
fn no_test_command_drops_the_port_nobody_listens_on() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut walked = 0;
    let mut by_name = 0;
    let mut listed_seen = vec![false; PORT_REMOVED.len()];
    let mut unlisted = Vec::new();
    for (path, text) in super::source_tree::files(&root, "rs") {
        let file = path
            .strip_prefix(&root)
            .expect("under the tests directory")
            .to_string_lossy()
            .into_owned();
        by_name += removals_by_name(&text);
        for (line, function, set_again) in removals_by_line(&text) {
            walked += 1;
            let listed = PORT_REMOVED
                .iter()
                .position(|(f, name, _)| *f == file && *name == function);
            match (listed, set_again) {
                (Some(entry), _) => listed_seen[entry] = true,
                (None, true) => {}
                (None, false) => unlisted.push(format!("{file}:{line} in fn {function}")),
            }
        }
    }
    assert_eq!(
        walked, by_name,
        "the line walk found {walked} removals of {PORT_VARIABLE} and the name search {by_name}"
    );
    assert!(
        walked > 0,
        "no removal of {PORT_VARIABLE} was found under {root:?}"
    );
    assert!(
        unlisted.is_empty(),
        "these drop {PORT_VARIABLE} and set no port again, so the command may ask 22087 or \
         28080 of this machine; delete the removal, or list the function with the reason its \
         command reaches no runner here:\n{}",
        unlisted.join("\n")
    );
    let stale: Vec<_> = PORT_REMOVED
        .iter()
        .zip(&listed_seen)
        .filter(|(_, seen)| !**seen)
        .map(|((file, function, _), _)| format!("{file} fn {function}"))
        .collect();
    assert!(stale.is_empty(), "listed and removing nothing: {stale:?}");
}

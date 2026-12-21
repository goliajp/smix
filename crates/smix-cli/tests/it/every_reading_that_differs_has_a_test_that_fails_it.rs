//! Every file whose read back can find a value other than the one asked
//! for, by the ledger of read backs, has a test that sees the command fail
//! on it with the five keys every surface gives such a failure; and every
//! command that changes something reads it back or says why it cannot.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The ledger's rows, each split at its tabs.
fn ledger() -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(repo().join("scripts/dev/read-backs.tsv"))
        .expect("the ledger of read backs is readable");
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

/// Each file with `D` rows, the file holding its test, and the test.
/// Rows of the MCP server are its own surface's and are left out here, as
/// is the stop of a phone through its runner, which only a flow makes.
const TESTED: [(&str, &str, &str); 36] = [
    (
        "crates/smix-cli/src/accessibility_cmd/app.rs",
        "crates/smix-cli/src/accessibility_cmd/app/tests.rs",
        "a_listing_whose_app_reads_otherwise_fails_with_what_it_read",
    ),
    (
        "crates/smix-cli/src/act/keyboard_left.rs",
        "crates/smix-cli/tests/it/a_keyboard_is_given_time_to_leave.rs",
        "a_keyboard_that_never_leaves_reads_the_same_at_its_last_two_looks",
    ),
    (
        "crates/smix-cli/src/app_data_cmd.rs",
        "crates/smix-cli/src/app_data_cmd.rs",
        "a_sandbox_still_holding_paths_fails_the_clear",
    ),
    (
        "crates/smix-cli/src/cmd/host_read_back.rs",
        "crates/smix-cli/src/cmd/host_read_back.rs",
        "a_capsule_not_recorded_after_its_start_fails_it",
    ),
    (
        "crates/smix-cli/src/cmd/host_read_back/runner.rs",
        "crates/smix-cli/src/cmd/host_read_back/runner/tests.rs",
        "a_runner_the_ledger_does_not_record_fails_the_up",
    ),
    (
        "crates/smix-cli/src/cmd/host_read_back/runner/by_device.rs",
        "crates/smix-cli/src/cmd/host_read_back/runner/by_device.rs",
        "a_process_still_running_after_the_stop_fails_the_down",
    ),
    (
        "crates/smix-cli/src/cmd/machine/read_back.rs",
        "crates/smix-cli/src/cmd/machine/read_back.rs",
        "things_still_left_after_a_cleanup_fail_it",
    ),
    (
        "crates/smix-cli/src/cmd/sim_settings.rs",
        "crates/smix-cli/src/cmd/sim_settings.rs",
        "panels_lit_otherwise_fail_the_fold",
    ),
    (
        "crates/smix-cli/src/emulator_away.rs",
        "crates/smix-cli/src/emulator_away.rs",
        "a_process_still_running_after_the_end_fails_it",
    ),
    (
        "crates/smix-cli/src/keyboard_cmd.rs",
        "crates/smix-cli/src/keyboard_cmd.rs",
        "full_access_read_otherwise_fails_the_write",
    ),
    (
        "crates/smix-cli/src/lease_cmd/read_back.rs",
        "crates/smix-cli/src/lease_cmd/read_back.rs",
        "a_claim_the_ledger_does_not_hold_fails",
    ),
    (
        "crates/smix-cli/src/lease_cmd/read_back/migration.rs",
        "crates/smix-cli/src/lease_cmd/read_back/migration.rs",
        "a_moved_ledger_not_found_again_fails_the_migration",
    ),
    (
        "crates/smix-cli/src/lock_cmd.rs",
        "crates/smix-cli/src/lock_cmd.rs",
        "a_simulator_read_unlocked_fails_the_lock",
    ),
    (
        "crates/smix-cli/src/navigation_cmd.rs",
        "crates/smix-cli/src/navigation_cmd.rs",
        "a_mode_read_otherwise_fails_the_switch",
    ),
    (
        "crates/smix-cli/src/permission_cmd/said.rs",
        "crates/smix-cli/src/permission_cmd/said.rs",
        "a_permission_read_in_another_state_fails",
    ),
    (
        "crates/smix-cli/src/record_cmd/read_back.rs",
        "crates/smix-cli/src/record_cmd/read_back.rs",
        "a_recorder_still_running_after_the_stop_fails_it",
    ),
    (
        "crates/smix-cli/src/registry_said.rs",
        "crates/smix-cli/src/registry_said.rs",
        "a_registration_the_registry_lacks_fails",
    ),
    (
        "crates/smix-cli/src/reverse_cmd.rs",
        "crates/smix-cli/src/reverse_cmd.rs",
        "a_port_missing_from_the_list_fails_the_reverse",
    ),
    (
        "crates/smix-cli/src/scope_lease/read_back.rs",
        "crates/smix-cli/src/scope_lease/read_back.rs",
        "a_scope_held_by_another_fails_the_hold",
    ),
    (
        "crates/smix-cli/src/settings_cmd/app.rs",
        "crates/smix-cli/src/settings_cmd/app.rs",
        "an_app_kept_in_another_language_fails_the_setting",
    ),
    (
        "crates/smix-cli/src/settings_cmd/read_back.rs",
        "crates/smix-cli/src/settings_cmd/read_back.rs",
        "a_setting_that_stays_otherwise_fails_the_change",
    ),
    (
        "crates/smix-cli/src/settings_cmd/result.rs",
        "crates/smix-cli/src/settings_cmd/result.rs",
        "a_defaults_file_read_otherwise_fails",
    ),
    (
        "crates/smix-cli/src/sim_delete.rs",
        "crates/smix-cli/src/sim_delete.rs",
        "an_avd_file_still_there_fails_the_delete",
    ),
    (
        "crates/smix-cli/src/sim_read_back.rs",
        "crates/smix-cli/src/sim_read_back.rs",
        "a_process_still_there_fails_the_stop",
    ),
    (
        "crates/smix-cli/src/sim_repair.rs",
        "crates/smix-cli/src/sim_repair.rs",
        "a_configuration_still_there_after_the_removal_fails_the_repair",
    ),
    (
        "crates/smix-cli/src/sim_shutdown.rs",
        "crates/smix-cli/src/sim_shutdown.rs",
        "a_device_still_listed_running_fails_the_shutdown",
    ),
    (
        "crates/smix-cli/src/sim_split.rs",
        "crates/smix-cli/src/sim_split.rs",
        "a_screen_no_longer_split_fails_the_split",
    ),
    (
        "crates/smix-cli/src/window_cmd.rs",
        "crates/smix-cli/tests/it/a_result_that_differs_fails.rs",
        "a_window_size_that_differs_fails_and_says_what_it_read",
    ),
    (
        "crates/smix-driver/src/orientation/turn_read.rs",
        "crates/smix-cli/src/orientation_cmd/read/tests.rs",
        "a_device_turned_otherwise_fails_the_turn",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/android.rs",
        "crates/smix-cli/tests/it/a_launch_or_a_stop_read_otherwise_fails.rs",
        "an_emulator_launch_with_nothing_resumed_and_no_process_fails_with_what_it_read",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/ios.rs",
        "crates/smix-cli/tests/it/a_launch_or_a_stop_read_otherwise_fails.rs",
        "a_simulator_launch_whose_app_has_no_process_fails_with_what_it_read",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/stopped.rs",
        "crates/smix-cli/tests/it/a_launch_or_a_stop_read_otherwise_fails.rs",
        "a_stop_whose_process_stays_fails_with_what_it_read",
    ),
    (
        "crates/smix-driver/src/typed_failure.rs",
        "crates/smix-cli/tests/it/a_result_that_differs_fails.rs",
        "a_fill_and_a_result_that_differ_print_the_same_five_keys",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/android.rs",
        "crates/smix-cli/src/outcome/held/lifecycle_reads.rs",
        "an_android_launch_whose_app_has_no_process_fails_the_launch",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/ios.rs",
        "crates/smix-cli/src/outcome/held/lifecycle_reads.rs",
        "a_simulator_launch_whose_app_has_no_process_fails_the_launch",
    ),
    (
        "crates/smix-sdk/src/app/lifecycle_read/stopped.rs",
        "crates/smix-cli/src/outcome/held/lifecycle_reads.rs",
        "a_stopped_app_still_running_at_the_bound_fails_the_stop",
    ),
];

/// The body of `fn name` in `text`, up to the next item at its indent.
fn body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let at = text.find(&format!("fn {name}("))?;
    let rest = &text[at..];
    let end = rest[1..]
        .find("\n    #[test]")
        .into_iter()
        .chain(rest[1..].find("\n#[test]"))
        .chain(rest[1..].find("\n}\n"))
        .min()
        .map_or(rest.len(), |end| end + 1);
    Some(&rest[..end])
}

#[test]
fn every_file_whose_reading_can_differ_has_a_test_that_fails_on_it() {
    let rows = ledger();
    let mcp = "crates/smix-mcp/";
    let with_d: BTreeSet<&str> = rows
        .iter()
        .filter(|row| row.get(2).is_some_and(|class| class == "D"))
        .map(|row| row[0].as_str())
        .collect();
    let left_out = with_d.iter().filter(|file| file.starts_with(mcp)).count();
    assert!(
        left_out > 0,
        "the MCP's rows are left out and none is there"
    );
    // a phone's stop through its runner is made by a flow, and no command
    // reaches it: the SDK's own tests fail on it
    let flow_only = "crates/smix-sdk/src/app/lifecycle/stop.rs";
    assert!(with_d.contains(flow_only), "{flow_only} has no D row");
    let wanted: BTreeSet<&str> = with_d
        .iter()
        .copied()
        .filter(|file| !file.starts_with(mcp) && *file != flow_only)
        .collect();
    let tested: BTreeSet<&str> = TESTED.iter().map(|(file, _, _)| *file).collect();
    assert_eq!(wanted, tested, "files with D rows and files with a test");
    println!("{} files with D rows, each with a test", wanted.len());
    assert!(!wanted.is_empty());
    let mut texts = BTreeMap::new();
    for (file, at, name) in TESTED {
        let text = texts
            .entry(at)
            .or_insert_with(|| std::fs::read_to_string(repo().join(at)).expect(at));
        let body = body(text, name).unwrap_or_else(|| panic!("{file}: no fn {name} in {at}"));
        let fails = [
            "fails_on_what_it_read(",
            "failed_result_of(",
            "FAILING_DIFFERS",
        ];
        assert!(
            fails.iter().any(|check| body.contains(check)),
            "{file}: {name} does not check the failure's five keys"
        );
    }
}

/// The verbs whose verdict is built in another file than the one that
/// prints their result, and those files.
const BUILT_IN: [(&str, &[&str]); 13] = [
    (
        "capsule down",
        &["crates/smix-cli/src/cmd/host_read_back.rs"],
    ),
    ("capsule up", &["crates/smix-cli/src/cmd/host_read_back.rs"]),
    ("down", &["crates/smix-cli/src/cmd/host_read_back.rs"]),
    ("sim create", &["crates/smix-cli/src/sim_read_back.rs"]),
    ("sim install", &["crates/smix-cli/src/sim_read_back.rs"]),
    (
        "sim launch",
        &["crates/smix-cli/src/sim_launch/read_back.rs"],
    ),
    (
        "sim locale",
        &["crates/smix-cli/src/settings_cmd/result.rs"],
    ),
    (
        "sim permission",
        &["crates/smix-cli/src/permission_cmd/said.rs"],
    ),
    ("sim repair", &["crates/smix-cli/src/sim_repair.rs"]),
    ("sim shutdown", &["crates/smix-cli/src/sim_shutdown.rs"]),
    ("sim split", &["crates/smix-cli/src/sim_split.rs"]),
    ("sim terminate", &["crates/smix-cli/src/sim_read_back.rs"]),
    (
        "system-popup-action",
        &["crates/smix-cli/src/act/read_back.rs"],
    ),
];

/// Each command that changes something either reads it back, with a row
/// in the ledger where its verdict is built, or is a constant that says
/// why nothing can be read; and the exact number of them.
#[test]
fn every_changing_command_reads_back_or_says_why_not() {
    let root = repo();
    let changes = std::fs::read_to_string(root.join("crates/smix-cli/src/outcome/changes.rs"))
        .expect("the table of changing commands is readable");
    let table = changes
        .split("changes! {")
        .nth(1)
        .expect("the table of rows after the macro");
    let table = table.split("\n}").next().expect("the end of the table");
    let mut rows = Vec::new();
    for row in table.split(';') {
        let Some((name, rest)) = row.split_once(" = ") else {
            continue;
        };
        let (kind, rest) = rest.split_once('(').expect("a kind");
        let verb = rest.split('"').nth(1).expect("a verb");
        rows.push((name.trim().to_owned(), kind.to_owned(), verb.to_owned()));
    }
    assert_eq!(rows.len(), 73, "{rows:#?}");
    let ledger_files: BTreeSet<String> = ledger().into_iter().map(|row| row[0].clone()).collect();
    let src = root.join("crates/smix-cli/src");
    let mut files = Vec::new();
    walk(&src, &mut files);
    let production: Vec<(String, String)> = files
        .iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|n| n != "tests.rs" && n != "changes.rs")
        })
        .map(|path| {
            let text = std::fs::read_to_string(path).expect("a source file");
            let text = text
                .split("\n#[cfg(test)]")
                .next()
                .unwrap_or_default()
                .to_owned();
            let name = path
                .strip_prefix(&root)
                .expect("in the repo")
                .display()
                .to_string();
            (name.replace("crates/smix-cli/../../", ""), text)
        })
        .collect();
    let built_in: BTreeMap<&str, &[&str]> = BUILT_IN.into_iter().collect();
    let (mut unread, mut read, mut through_another) = (0, 0, BTreeSet::new());
    for (name, kind, verb) in &rows {
        if kind == "Unread" {
            unread += 1;
            continue;
        }
        let users: Vec<&String> = production
            .iter()
            .filter(|(_, text)| has_word(text, name))
            .map(|(file, _)| file)
            .collect();
        let direct = users.iter().any(|file| ledger_files.contains(*file));
        if !direct {
            let files = built_in
                .get(verb.as_str())
                .unwrap_or_else(|| panic!("{verb}: no ledger row where it is printed: {users:?}"));
            for file in *files {
                assert!(
                    ledger_files.contains(*file),
                    "{verb}: {file} has no ledger row"
                );
            }
            through_another.insert(verb.as_str());
        }
        read += 1;
    }
    let named: BTreeSet<&str> = built_in.keys().copied().collect();
    assert_eq!(
        through_another, named,
        "verbs said to be read in another file"
    );
    assert_eq!((unread, read), (17, 56));
}

fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !part(before) && !part(after)
    })
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

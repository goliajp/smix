//! A command that changes state says whether the change was read back.
//!
//! `fill` printed `filled` once the runner had typed, `sim settings` printed
//! the value it had been asked to set, and a script could not tell a change
//! that was read back from one that was only sent. Every such command now
//! prints one result with `verified` in it, and a command that cannot read
//! what it changed says `verified: false` and why, instead of leaving the
//! reader to assume.

use super::one_name_per_meaning::{has_long, leaves};
use super::source_tree;
use std::path::Path;
use std::sync::OnceLock;

#[allow(
    dead_code,
    reason = "the binary prints through each constant; this reads the rows"
)]
#[path = "../../src/outcome/changes.rs"]
pub(super) mod changes;
#[allow(dead_code, reason = "the table names its words; the tests read them")]
#[path = "../../src/outcome/read_from.rs"]
pub(super) mod read_from;
#[path = "result_call_sites.rs"]
mod result_call_sites;

use changes::{ALL, Readback, Row};

/// The commands of the act family: the ones that touch, type and gesture
/// through a runner.
const ACT: [&str; 14] = [
    "clear",
    "drag",
    "fill",
    "hide-keyboard",
    "hover",
    "long-press",
    "pinch",
    "press-key",
    "rotate-crown",
    "scroll",
    "swipe",
    "system-popup-action",
    "tap",
    "window-size",
];

/// The one command that changes state and cannot print a result: it hands
/// through what simctl prints.
const HANDS_THROUGH: &str = "sim exec";

#[test]
fn the_table_names_every_command_that_changes_state_once() {
    assert_eq!(ALL.len(), 74, "commands that change state");
    let count = |want: fn(&Readback) -> bool| ALL.iter().filter(|r| want(&r.readback)).count();
    assert_eq!(count(|r| matches!(r, Readback::Read)), 46, "read back");
    assert_eq!(
        count(|r| matches!(r, Readback::ReadAt(_))),
        6,
        "read back where a setting the command wrote is kept"
    );
    assert_eq!(
        count(|r| matches!(r, Readback::ReadAtOneOf(_))),
        1,
        "read back where the path taken says"
    );
    assert_eq!(
        count(|r| matches!(r, Readback::Unread(_))),
        17,
        "never read back"
    );
    assert_eq!(
        count(|r| matches!(r, Readback::InPart(_))),
        4,
        "read back in some cases"
    );
    for pair in ALL.windows(2) {
        assert!(
            pair[0].verb < pair[1].verb,
            "`{}` is not after `{}`: a command is listed twice or out of order",
            pair[1].verb,
            pair[0].verb
        );
    }
    let leaves = leaves();
    let mut without_json = Vec::new();
    for row in ALL {
        assert_eq!(
            row.name,
            row.verb.to_uppercase().replace([' ', '-'], "_"),
            "the constant of `smix {}`",
            row.verb
        );
        let (_, help) = leaves
            .iter()
            .find(|(path, _)| path.join(" ") == row.verb)
            .unwrap_or_else(|| panic!("`smix {}` is in the table and is not a command", row.verb));
        if !has_long(help, "json") {
            without_json.push(row.verb);
        }
        if let Readback::Unread(why) | Readback::InPart(why) = row.readback {
            assert!(!why.is_empty(), "`smix {}` gives no reason", row.verb);
        }
    }
    assert_eq!(without_json, [HANDS_THROUGH]);
}

/// The rows no command prints through yet, [`HANDS_THROUGH`] aside.
fn not_printing() -> Vec<&'static Row> {
    static READ: OnceLock<Vec<&'static Row>> = OnceLock::new();
    READ.get_or_init(read_not_printing).clone()
}

fn read_not_printing() -> Vec<&'static Row> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&root, "rs");
    assert!(src.len() > 100, "only {} files read under src/", src.len());
    let code = result_call_sites::command_code(&root, &src);
    let call_sites = |name| result_call_sites::printed_from(&code, name);
    assert_eq!(
        call_sites("SIM_EXEC"),
        0,
        "`smix {HANDS_THROUGH}` takes no --json and has no result to print"
    );
    ALL.iter()
        .filter(|row| row.verb != HANDS_THROUGH)
        .filter(|row| call_sites(row.name) == 0)
        .collect()
}

fn said_missing(rows: &[&Row]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "`smix {}` changes state and does not print through the result type: \
                 no command code under src/ builds a result from `changes::{}` and prints it",
                row.verb, row.name
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_command_that_changes_state_prints_through_the_one_result_type() {
    let missing = not_printing();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
    assert_eq!(ALL.len() - missing.len(), 74);
}

#[test]
fn the_act_family_prints_through_the_one_result_type() {
    let listed = ACT
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 14, "act commands in the table");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| ACT.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

pub(super) fn reason_of(verb: &str) -> &'static str {
    let row = ALL
        .iter()
        .find(|row| row.verb == verb)
        .unwrap_or_else(|| panic!("`{verb}` is not in the table"));
    match row.readback {
        Readback::Unread(why) | Readback::InPart(why) => why,
        Readback::Read | Readback::ReadAt(_) | Readback::ReadAtOneOf(_) => {
            panic!("`{verb}` is read back and has no reason")
        }
    }
}

const SET_ON_A_DEVICE: [&str; 14] = [
    "sim accessibility",
    "sim keyboard",
    "sim keychain-reset",
    "sim locale",
    "sim lock",
    "sim navigation",
    "sim orientation",
    "sim permission",
    "sim posture",
    "sim reverse",
    "sim settings",
    "sim split",
    "sim stay-awake",
    "sim wake",
];

#[test]
fn the_commands_that_set_something_on_a_device_print_through_the_one_result_type() {
    let listed = SET_ON_A_DEVICE
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 14, "device-setting commands in the table");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| SET_ON_A_DEVICE.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

/// The commands that change what this machine holds and are neither a
/// `sim` command nor a touch: runners, capsules, recordings, leases, the
/// teardowns, and the ones that only write a file.
const HOST: [&str; 27] = [
    "annotate",
    "authoring capture-taps",
    "authoring capture-tree",
    "authoring generate",
    "authoring propose",
    "authoring sample-tree",
    "capsule down",
    "capsule up",
    "cleanup",
    "down",
    "lease acquire",
    "lease claim",
    "lease clear",
    "lease migrate",
    "lease prune",
    "lease reconcile",
    "lease release",
    "lease renew",
    "lease scope",
    "migrate",
    "record start",
    "record stop",
    "runner cycle",
    "runner down",
    "runner install",
    "runner uninstall",
    "runner up",
];

#[test]
fn the_host_family_prints_through_the_one_result_type() {
    let listed = HOST
        .iter()
        .filter(|verb| ALL.iter().any(|row| row.verb == **verb))
        .count();
    assert_eq!(listed, 27, "host commands in the table");
    // with the act family and `sim …`, every row of the table
    let neither = ALL
        .iter()
        .filter(|row| !HOST.contains(&row.verb) && !ACT.contains(&row.verb))
        .filter(|row| !row.verb.starts_with("sim "))
        .map(|row| row.verb)
        .collect::<Vec<_>>();
    assert_eq!(neither, [""; 0], "rows no family has");
    let missing: Vec<&Row> = not_printing()
        .into_iter()
        .filter(|row| HOST.contains(&row.verb))
        .collect();
    assert!(missing.is_empty(), "{}", said_missing(&missing));
}

/// The table's reason for a command that is not read back, for the test
/// files that hold one family's commands to it.
pub(super) fn table_reason(verb: &str) -> &'static str {
    reason_of(verb)
}

/// The reasons a swipe, a drag and a key give are the ones the MCP tools
/// give for the same acts: the table names them and writes none itself.
#[test]
fn the_reasons_shared_with_the_mcp_tools_are_defined_once() {
    let table = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/outcome/changes.rs");
    let table = std::fs::read_to_string(table).expect("src/outcome/changes.rs");
    let rows = [
        r#"DRAG = Unread("drag", smix_input::unread::DRAG);"#,
        r#"PRESS_KEY = ReadInPart("press-key", smix_input::unread::PRESS_KEY);"#,
        r#"SWIPE = Unread("swipe", smix_input::unread::SWIPE);"#,
    ];
    let mut walked = 0;
    for row in rows {
        assert_eq!(
            table.matches(row).count(),
            1,
            "the table does not read its reason from the shared sentence: no `{row}`"
        );
        walked += 1;
    }
    assert_eq!(walked, 3);
    assert_eq!(reason_of("drag"), smix_input::unread::DRAG);
    assert_eq!(reason_of("press-key"), smix_input::unread::PRESS_KEY);
    assert_eq!(reason_of("swipe"), smix_input::unread::SWIPE);
}

//! A `sim` command that sets or reads a device's state and fails says
//! whose failure it is.
//!
//! Each of these printed `cause: "unknown"` beside a sentence the command
//! had built itself: a permission nobody named that way, a `--since` that
//! is not a time, an app the device does not have. The sentence said what
//! was wrong and the result did not say whose it was to put right.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;

/// One way a command fails: where the sentence is built, the command line
/// that reaches it, what the stand-in `adb` answers, and what is printed.
pub(super) struct Row {
    /// `file:function`, and what fails there.
    pub(super) place: &'static str,
    pub(super) args: Vec<String>,
    /// Arms of the stand-in `adb`, tried before it takes anything else.
    pub(super) adb: &'static str,
    pub(super) cause: &'static str,
    pub(super) message: String,
}

pub(super) fn row(
    place: &'static str,
    args: &[&str],
    adb: &'static str,
    cause: &'static str,
    message: impl Into<String>,
) -> Row {
    Row {
        place,
        args: args.iter().map(ToString::to_string).collect(),
        adb,
        cause,
        message: message.into(),
    }
}

/// Run every row against stand-in tools; how many were driven.
pub(super) fn drive(tag: &str, rows: &[Row]) -> usize {
    let mut driven = 0;
    // every row is read before any is judged, so one run shows them all
    let mut wrong = Vec::new();
    for row in rows {
        let host = Host::with_adb(tag, &format!("{}\n{}", listed(), row.adb));
        let mut line: Vec<&str> = row.args.iter().map(String::as_str).collect();
        line.push("--json");
        let out = host.run(&line);
        let place = row.place;
        assert_eq!(out.status.code(), Some(1), "{place}: {}", text(&out));
        let said = object(&out, place);
        assert_eq!(said["ok"], false, "{place}: {said}");
        assert_eq!(said["message"], row.message.as_str(), "{place}: {said}");
        // the sentence on stderr is the one in the result
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("error: {}", row.message)),
            "{place}: stderr does not say the sentence: {stderr}"
        );
        if said["cause"] != row.cause {
            wrong.push(format!("{place}: {} and not {}", said["cause"], row.cause));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "whose failure each row is");
    driven
}

fn rows() -> Vec<Row> {
    let unknown_permission = smix_sdk::device_control::Permission::from_name("nonsense")
        .expect_err("no permission has this name");
    vec![
        row(
            "permission_cmd.rs:run, a permission name there is none of",
            &[
                "sim",
                "permission",
                "--device",
                EMULATOR,
                "--app",
                APP,
                "nonsense",
            ],
            "",
            "flow",
            unknown_permission,
        ),
        row(
            "sim_log.rs:run, a --since that is not a time",
            &["sim", "log", "--device", EMULATOR, "--since", "nonsense"],
            "",
            "flow",
            "--since \"nonsense\" is neither a span back from now (90s, 10m, 2h) nor a time \
             today (14:05, 14:05:30)",
        ),
        row(
            "sim_log.rs:run, an app the device does not have",
            &["sim", "log", "--device", EMULATOR, "--app", APP],
            "",
            "flow",
            format!("{APP} is not installed on {EMULATOR}, so it has no log lines"),
        ),
        row(
            "navigation_cmd.rs:failed, the device answers with no mode",
            &["sim", "navigation", "--device", EMULATOR],
            "*navigation_mode*) echo null; exit 0;;",
            "device",
            format!(
                "{EMULATOR}: navigation_mode reads \"null\", not 0, 1 or 2 — Android 10 and \
                 later keep one"
            ),
        ),
        row(
            "terminate_cmd.rs:reclaim, adb answers pidof with no process id",
            &[
                "sim",
                "terminate",
                "--device",
                EMULATOR,
                "--app",
                APP,
                "--reclaim",
            ],
            "*pidof*) echo not-a-pid; exit 0;;",
            "smix",
            format!(
                "adb shell pidof {APP} returned malformed output: {EMULATOR}: pidof did not \
                 return process IDs"
            ),
        ),
        row(
            "terminate_cmd.rs:reclaim, the device has the app in front",
            &[
                "sim",
                "terminate",
                "--device",
                EMULATOR,
                "--app",
                APP,
                "--reclaim",
            ],
            "*pidof*) echo 4321; exit 0;;\n\
             *dumpsys\\ activity\\ activities*) \
             echo '  ResumedActivity: ActivityRecord{27c287f u0 com.example.app/.Main t12}'; \
             exit 0;;",
            "device",
            format!(
                "{APP} is in front, and the system never takes the app in front; send it to \
                 the background first (`smix press-key home --device {EMULATOR}`)"
            ),
        ),
        row(
            "settings_cmd/asked.rs:parse, a word that is not name=value",
            &["sim", "settings", "--device", EMULATOR, "nonsense"],
            "",
            "flow",
            "\"nonsense\": expected name=value",
        ),
        row(
            "settings_cmd/asked.rs:parse, a value neither platform takes",
            &[
                "sim",
                "settings",
                "--device",
                EMULATOR,
                "airplane-mode=purple",
            ],
            "",
            "flow",
            "airplane-mode: expected on or off, got \"purple\"",
        ),
    ]
}

#[test]
fn a_setting_command_that_fails_says_whose_failure_it_is() {
    let rows = rows();
    let driven = drive("setting-failure", &rows);
    assert_eq!(driven, rows.len());
    assert_eq!(driven, 8);
}

/// The sentence that lists every setting is long and the list is the
/// code's: the result carries the words stderr does, and names the caller.
#[test]
fn a_setting_nobody_named_that_way_is_the_caller_s() {
    let host = Host::with_adb("setting-unnamed", &listed());
    let out = host.run(&[
        "sim",
        "settings",
        "--device",
        EMULATOR,
        "nonsense=1",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "a setting there is none of");
    let message = said["message"].as_str().expect("a sentence");
    assert!(
        message.starts_with("no setting named \"nonsense\"; there are "),
        "{said}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&format!("error: {message}")), "{stderr}");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "flow", "{said}");
}

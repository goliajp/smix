//! The results of the commands that read back what they changed, read the
//! same way by every test: each helper checks `lookedMs` by the verb, and
//! its `_as` form as the test says, for a read that fails by construction.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_read_back_says_how_long_it_looked::{Looked, result_keys_as};
use super::a_scope_is_taken_in_turn::text;
use super::host_state_is_read_back::RESULT_KEYS;
use serde_json::Value;
use std::process::{Command, Output};

/// What a result that changes state carries, whatever it says.
pub(super) fn result(out: &Output, what: &str) -> Value {
    result_as(out, what, Looked::ByVerb)
}

/// [`result`], with `lookedMs` checked as `looked` says.
pub(super) fn result_as(out: &Output, what: &str, looked: Looked) -> Value {
    let said = object(out, what);
    let mut keys = result_keys_as(&said, looked);
    // a result that is not ok says whose failure it is, and no other does
    assert_eq!(said["cause"].is_string(), said["ok"] == false, "{said}");
    keys.retain(|key| *key != "cause");
    assert_eq!(keys, RESULT_KEYS, "`{what}`: {said}");
    said
}

/// The result of a command that exited 0, with the device it acted on.
pub(super) fn done(host: &Host, args: &[&str]) -> Value {
    done_as(host, args, Looked::ByVerb)
}

/// [`done`], with `lookedMs` checked as `looked` says.
pub(super) fn done_as(host: &Host, args: &[&str], looked: Looked) -> Value {
    let mut line = args.to_vec();
    line.push("--json");
    let out = host.run(&line);
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}\nadb was asked:\n{}",
        text(&out),
        host.asked().join("\n")
    );
    let said = result_as(&out, &what, looked);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], args[..2].join(" "), "`{what}`: {said}");
    said
}

/// The result `command` printed with `--json`, having exited 0: the seven
/// fields of a result and, beside them, exactly `own`.
pub(super) fn result_with(command: Command, verb: &str, own: &[&str]) -> Value {
    result_with_as(command, verb, own, Looked::ByVerb)
}

/// [`result_with`], with `lookedMs` checked as `looked` says.
pub(super) fn result_with_as(
    mut command: Command,
    verb: &str,
    own: &[&str],
    looked: Looked,
) -> Value {
    let out = command
        .arg("--json")
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_OWNER")
        .output()
        .expect("smix runs");
    let what = format!("smix {verb} --json");
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert!(
        said.get("verified").is_some(),
        "`{what}` changes state and its result has no `verified`: {said}"
    );
    let keys = result_keys_as(&said, looked);
    let mut wanted: Vec<&str> = RESULT_KEYS.iter().chain(own).copied().collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "`{what}`: {said}");
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], verb, "`{what}`: {said}");
    said
}

/// `smix` on `host`, exited 0, with its result; the adb server's port is
/// one nothing listens on, so an adb server this machine runs is not asked.
pub(super) fn said(host: &Host, args: &[&str]) -> Value {
    said_as(host, args, Looked::ByVerb)
}

/// [`said`], with `lookedMs` checked as `looked` says.
pub(super) fn said_as(host: &Host, args: &[&str], looked: Looked) -> Value {
    let refused = super::nobody_listens::nobody_listens();
    let mut line = args.to_vec();
    line.push("--json");
    let out = host
        .command(&line)
        .env("ANDROID_ADB_SERVER_PORT", &refused)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}\nadb was asked:\n{}",
        text(&out),
        host.asked().join("\n")
    );
    let said = result_as(&out, &what, looked);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    said
}

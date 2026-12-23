//! A setting the device took and reads otherwise fails the command, which
//! says what it read; a setting the device has no place for is refused before
//! anything is sent.
//!
//! `sim permission` on an emulator exited 1 when the package's line still
//! read the old grant, though `pm grant` had been sent and had exited 0;
//! asked for a permission Android does not have it sent nothing and said
//! `ok: true`. `sim reverse --remove` read a list it could not parse as a
//! list without the port in it.

use super::a_device_setting_is_read_back::{adb_answering, emulator, result_with, why};
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::fails_on_what_it_read;
use super::every_command_answers_in_json::EMULATOR;

/// `smix sim <args>` against a stand-in adb answering `arms`: its exit
/// code, everything it printed, and what adb was asked.
fn ran_with(tag: &str, arms: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let m = machine(tag);
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = adb_answering(bin.path(), arms);
    let mut line = vec!["sim"];
    line.extend(args);
    let out = smix(&m, &line)
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_DEVICE")
        .env("HOME", &m)
        .current_dir(bin.path())
        .output()
        .expect("smix runs");
    let asked = std::fs::read_to_string(bin.path().join("adb.log")).unwrap_or_default();
    std::fs::remove_dir_all(&m).unwrap();
    (out.status.code(), text(&out), asked)
}

const CAMERA: &str = "android.permission.CAMERA";

/// What `dumpsys package` prints of one runtime permission.
fn package_reads(line: &str) -> String {
    format!("*dumpsys*package*) echo '    runtime permissions:'; echo '      {line}';;")
}

#[test]
fn a_permission_that_reads_otherwise_fails_the_grant() {
    let args = [
        "permission",
        "--device",
        EMULATOR,
        "--app",
        "a.b",
        "camera",
        "grant",
    ];
    let denied = package_reads(&format!("{CAMERA}: granted=false, flags=[ USER_SET ]"));
    let (said, asked) = result_with("permission-denied", &denied, &args);
    assert!(
        asked.contains(&format!("shell pm grant a.b {CAMERA}")),
        "the grant was not sent:\n{asked}"
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    fails_on_what_it_read(&said, "sim permission");
    assert!(
        why(&said).contains("granted=false"),
        "the reason does not say what was read: {said}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "state": "denied", "read": "grant-record" }),
        "{said}"
    );

    let granted = package_reads(&format!("{CAMERA}: granted=true, flags=[ USER_SET ]"));
    let (said, _) = result_with("permission-granted", &granted, &args);
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "state": "granted", "read": "grant-record" }),
        "{said}"
    );
}

/// `faceid` has no Android counterpart: nothing is sent and the command
/// does not answer `ok`.
#[test]
fn a_permission_android_does_not_have_is_refused_before_anything_is_sent() {
    let mut refused = 0;
    for name in ["faceid", "homekit", "health", "reminders"] {
        let args = [
            "permission",
            "--device",
            EMULATOR,
            "--app",
            "a.b",
            name,
            "grant",
        ];
        let (code, said, asked) = ran_with("permission-absent", "", &args);
        // a usage error: the permission typed cannot apply to this kind
        // of device, and the command line is what has to change. It was 1
        // while only `runner up --team` answered 2 for that kind of mistake
        assert_eq!(
            code,
            Some(2),
            "`sim permission {name} grant` on an emulator did not fail: {said}"
        );
        assert!(
            said.contains(name) && said.contains("Android"),
            "the refusal does not name the permission and the platform: {said}"
        );
        assert!(
            !asked.contains(" pm "),
            "a permission Android does not have was sent to it:\n{asked}"
        );
        refused += 1;
    }
    assert_eq!(refused, 4);
}

#[test]
fn a_reverse_list_with_a_line_that_is_not_a_pair_is_not_read_as_closed() {
    let close = ["reverse", "--device", EMULATOR, "8081", "--remove"];
    // a line with one tcp port in it: the device's port, open onto something
    // that is not a host port
    let (said, asked) = result_with(
        "reverse-other-format",
        "*reverse*--list*) echo 'host-34 tcp:8081 localabstract:devtools';;",
        &close,
    );
    assert!(
        asked.contains("reverse --remove tcp:8081"),
        "the port was not closed:\n{asked}"
    );
    assert_eq!(
        said["verified"], false,
        "a list with a line smix cannot read was read as not holding the port: {said}"
    );
    assert!(
        why(&said).contains("host-34 tcp:8081 localabstract:devtools"),
        "the reason does not give the line that was not understood: {said}"
    );
    assert!(said["after"].is_null(), "{said}");
}

#[test]
fn a_stay_awake_that_reads_off_fails_the_command() {
    let args = ["stay-awake", "--device", EMULATOR, "on"];
    let (said, asked) = result_with(
        "stay-awake-off",
        "*settings*get*stay_on_while_plugged_in*) echo 0;;",
        &args,
    );
    assert!(
        asked.contains("shell svc power stayon true"),
        "the setting was not written:\n{asked}"
    );
    assert_eq!(said["verified"], false, "{said}");
    fails_on_what_it_read(&said, "sim stay-awake");
    assert_eq!(
        why(&said),
        "asked for stay-awake on and stay_on_while_plugged_in reads 0",
        "{said}"
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "stayAwake": false, "read": "settings-store" }),
        "{said}"
    );
}

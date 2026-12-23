//! `smix sim list` when simctl gives no list: that is not "no simulators".
//! The command fails as `status` does with a part it could not read, says
//! why, and still lists the Android devices.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::LIST_FAILS;
use super::every_command_answers_in_json::EMULATOR;

fn unread() -> Host {
    let host = Host::with_adb("list-unread", &listed());
    host.xcrun(&format!(
        "simctl\\ list*) echo '{LIST_FAILS}' >&2; exit 1;;"
    ));
    host
}

#[test]
fn a_failed_simulator_list_fails_the_command_and_keeps_the_android_rows() {
    let host = unread();
    let out = host.run(&["sim", "list", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one object");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verb"], "sim list", "{said}");
    // simctl ended in failure and gave words only
    assert_eq!(said["cause"], "unknown", "{said}");
    let why = said["message"].as_str().expect("a sentence");
    assert!(
        why.contains("simulators are not in this list") && why.contains(LIST_FAILS),
        "{why}"
    );
    let ids: Vec<_> = said["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("the Android devices were left out: {said}"))
        .iter()
        .map(|d| d["id"].clone())
        .collect();
    assert_eq!(ids, [EMULATOR], "{said}");
}

#[test]
fn the_text_says_it_on_stderr_and_still_lists_the_android_devices() {
    let host = unread();
    let out = host.run(&["sim", "list"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.lines().any(|l| l.starts_with(EMULATOR)),
        "the emulator is not listed: {stdout}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("error: ") && stderr.contains(LIST_FAILS),
        "{stderr}"
    );
}

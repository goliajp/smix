//! An `xcrun simctl` that gives no list has not said there are no
//! simulators: `status` and `doctor` say what they did not read, and `run`
//! and `runner up` do not drive a simulator that may have been started
//! outside smix.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{LIST_FAILS, SIMULATOR};
use super::every_command_answers_in_json::EMULATOR;

/// A simulator that is on; smix neither booted nor claimed it.
fn booted() -> String {
    format!(
        "simctl\\ list\\ devices*) echo '{{\"devices\":{{\"com.apple.CoreSimulator.SimRuntime.iOS-26-0\":\
         [{{\"udid\":\"{SIMULATOR}\",\"name\":\"made up\",\"state\":\"Booted\",\"isAvailable\":true}}]}}}}'; exit 0;;"
    )
}

/// simctl names its runtimes and then fails to list the devices.
fn fails() -> String {
    format!(
        "simctl\\ list\\ runtimes*) echo '{{\"runtimes\":[{{\"identifier\":\"r\",\"name\":\"iOS 26.0\",\
         \"version\":\"26.0\",\"isAvailable\":true}}]}}'; exit 0;;\n\
         simctl\\ list*) echo '{LIST_FAILS}' >&2; exit 1;;"
    )
}

/// `ipad` registered, adb listing one emulator, and then simctl failing.
fn host(tag: &str) -> Host {
    let host = Host::with_adb(tag, &listed());
    host.xcrun(&booted());
    let out = host.run(&["sim", "register", "ipad", "--device", SIMULATOR]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let flow = format!("appId: {APP}\n---\n- launchApp\n");
    std::fs::write(host.at("flow.yaml"), flow).expect("the temp dir is writable");
    host.xcrun(&fails());
    host
}

#[test]
fn status_fails_and_says_which_devices_it_did_not_read() {
    let host = host("simctl-status");
    let out = host.run(&["status", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "status --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let unread = said["unreadable"].as_array().expect("a list");
    assert_eq!(unread.len(), 1, "{said}");
    assert_eq!(unread[0]["cause"], "host", "{said}");
    let why = unread[0]["message"].as_str().expect("a sentence");
    assert!(
        why.contains("which simulators run here") && why.contains(LIST_FAILS),
        "{why}"
    );
    let ids: Vec<_> = said["devices"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|d| d["id"].clone())
        .collect();
    assert_eq!(ids, [EMULATOR], "{said}");
}

#[test]
fn status_of_one_device_says_it_only_for_a_simulator() {
    let host = host("simctl-status-one");
    let mut asked = 0;
    for (device, code) in [("ipad", 1), (SIMULATOR, 1), (EMULATOR, 0)] {
        let out = host.run(&["status", "--device", device, "--json"]);
        let said = object(&out, "status --device --json");
        assert_eq!(out.status.code(), Some(code), "{device}: {said}");
        let unread = said["unreadable"].as_array().expect("a list").len();
        assert_eq!(unread, usize::from(code == 1), "{device}: {said}");
        asked += 1;
    }
    assert_eq!(asked, 3);
}

#[test]
fn doctor_counts_no_simulators_it_did_not_read() {
    let host = host("simctl-doctor");
    let out = host.run(&["doctor", "--json", "--runner-port", "9"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "doctor --json");
    assert_eq!(said["ready"], false, "{said}");
    let checks = said["checks"].as_array().expect("checks");
    let mut read = 0;
    // the emulator adb lists is nobody's, which blocks whatever was not read
    let expected = [("device", "skipped"), ("devices-outside-smix", "blocked")];
    for (id, status) in expected {
        let check = checks
            .iter()
            .find(|c| c["id"] == id)
            .expect("the check is there");
        assert_eq!(check["status"], status, "{check}");
        let detail = check["detail"].as_str().expect("a sentence");
        assert!(
            detail.contains("not read") && detail.contains(LIST_FAILS),
            "{detail}"
        );
        read += 1;
    }
    assert_eq!(read, 2);
    let next = said["next"]["command"].as_str().expect("a command");
    assert!(!next.contains("simctl create"), "{next}");
}

/// Why `smix <args> --json` did not drive the simulator, as the host's.
fn refused(host: &Host, args: &[&str]) -> String {
    let mut line = args.to_vec();
    line.push("--json");
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, &line.join(" "));
    assert_eq!(said["cause"], "host", "{said}");
    let why = said["error"].as_str().or(said["message"].as_str());
    why.expect("a sentence").to_string()
}

#[test]
fn run_does_not_drive_a_simulator_it_could_not_ask_about() {
    let mut refusals = 0;
    for device in ["ipad", SIMULATOR] {
        let host = host("simctl-run");
        // a port nobody listens on, for a run let through in error
        let run = ["run", "flow.yaml", "--device", device, "--runner-port", "9"];
        let why = refused(&host, &run);
        assert!(
            why.contains("started outside smix") && why.contains(LIST_FAILS),
            "{device}: {why}"
        );
        refusals += 1;
    }
    assert_eq!(refusals, 2);
}

// off a Mac nothing can be brought up on a simulator, listed or not
#[cfg(target_os = "macos")]
#[test]
fn runner_up_does_not_drive_a_simulator_it_could_not_ask_about() {
    let host = host("simctl-runner");
    let up = ["runner", "up", "--app", APP, "--device", "ipad"];
    let why = refused(&host, &[&up[..], &["--runner-port", "9"]].concat());
    assert!(why.contains(LIST_FAILS), "{why}");
}

/// simctl is never asked about an Android device or a phone.
#[test]
fn run_on_another_kind_of_device_is_not_refused_for_simctl() {
    let phone = "5A5A5A5A-0000-4000-8000-0000000051C3";
    let host = host("simctl-run-others");
    let out = host.run(&[
        "sim",
        "register",
        "iphone",
        "--device",
        phone,
        "--kind",
        "physical-ios",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let before = host.asked_xcrun().len();
    let mut ran = 0;
    for device in [EMULATOR, "iphone"] {
        // a port nobody listens on ends the run once the device was let through
        let out = host.run(&["run", "flow.yaml", "--device", device, "--runner-port", "9"]);
        let said = text(&out);
        assert!(!said.contains(LIST_FAILS), "{device}: {said}");
        ran += 1;
    }
    assert_eq!(ran, 2);
    let asked = host.asked_xcrun().split_off(before);
    assert!(
        asked.iter().all(|l| !l.starts_with("simctl list")),
        "{asked:?}"
    );
}

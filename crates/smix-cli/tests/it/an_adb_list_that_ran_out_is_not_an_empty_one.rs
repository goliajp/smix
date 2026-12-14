//! An adb that starts and never answers `adb devices`: no command takes
//! the list it did not give for a list with nothing in it.
//!
//! The call ends at its limit. Read as "no devices", that had `sim list`
//! print a list without the running emulators and exit 0, `sim register`
//! write a running emulator down as off, and `sim boot` start a second
//! emulator. Each row here waits the real limit out; what `doctor`,
//! `status`, `runner up` and a verb say is judged from the error value.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use smix_adb::bounded::SERVER_BOUND;
use std::process::Output;
use std::time::{Duration, Instant};

const SIMULATOR: &str = "00000000-0000-4000-8000-0000000005A1";

/// What adb did, in the words every one of these commands passes on.
const RAN_OUT: &str = "did not answer in 30 s";

/// An adb that lists and never ends.
const STALLED: &str = "devices*) exec sleep 600;;";

/// A host with the AVD `made_up`, one simulator, and an `adb` of these arms.
fn host(tag: &str, adb: &str) -> Host {
    let host = Host::with_adb(tag, adb);
    host.xcrun(&format!(
        "simctl\\ list\\ devices*) echo '{{\"devices\":{{\"com.apple.CoreSimulator.SimRuntime.iOS-26-0\":\
         [{{\"udid\":\"{SIMULATOR}\",\"name\":\"made up\",\"state\":\"Shutdown\",\"isAvailable\":true}}]}}}}'; exit 0;;"
    ));
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join("made_up.ini"), "").expect("the temp dir is writable");
    host
}

const REGISTER: [&str; 10] = [
    "sim", "register", "pixel", "--device", EMULATOR, "--kind", "emulator", "--avd", "made_up",
    "--json",
];

/// How often the list was asked for.
fn looks(host: &Host) -> usize {
    let asked = host.asked();
    asked.iter().filter(|a| a.starts_with("devices")).count()
}

/// The command fails as this machine's, in adb's words.
fn is_the_host_s(out: &Output, command: &str) -> serde_json::Value {
    assert_eq!(out.status.code(), Some(1), "{}", text(out));
    let said = object(out, command);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    // a result read back says it in `why`, any other failure in `message`
    let sentence = said["why"].as_str().or(said["message"].as_str());
    assert!(sentence.is_some_and(|s| s.contains(RAN_OUT)), "{said}");
    said
}

#[test]
fn sim_list_ends_at_the_limit_keeps_the_simulators_and_says_the_android_devices_were_not_read() {
    let host = host("ran-out-list", STALLED);
    let began = Instant::now();
    let out = host.run(&["sim", "list", "--json"]);
    let took = began.elapsed();
    let said = is_the_host_s(&out, "sim list --json");
    assert_eq!(said["devices"][0]["id"], SIMULATOR, "{said}");
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|m| m.contains("the Android devices are not in this list")),
        "{said}"
    );
    assert_eq!(looks(&host), 1, "{:?}", host.asked());
    assert!(
        (SERVER_BOUND..SERVER_BOUND + Duration::from_secs(20)).contains(&took),
        "it took {took:?}"
    );
}

#[test]
fn sim_register_does_not_write_the_emulator_down_as_off() {
    let host = host("ran-out-register", STALLED);
    let out = host.run(&REGISTER);
    is_the_host_s(&out, "sim register --json");
    assert_eq!(looks(&host), 1, "{:?}", host.asked());
    let recorded = host.run(&["sim", "list", "--registered", "--json"]);
    let recorded = object(&recorded, "sim list --registered --json");
    assert_eq!(recorded["devices"], serde_json::json!([]), "{recorded}");
}

#[test]
fn sim_boot_starts_nothing() {
    let host = host(
        "ran-out-boot",
        "devices*) echo 'List of devices attached'; exit 0;;",
    );
    host.emulator();
    let registered = host.run(&REGISTER);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    host.adb(STALLED);
    let before = looks(&host);
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    assert_eq!(
        host.asked_emulator(),
        Vec::<String>::new(),
        "an emulator was started beside one that may be running\n{}",
        text(&out)
    );
    let said = is_the_host_s(&out, "sim boot --json");
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|m| m.contains("whether") && m.contains(EMULATOR)),
        "{said}"
    );
    // which devices run, asked before leftovers are reclaimed, and whether
    // this one does
    assert_eq!(looks(&host) - before, 2, "{:?}", host.asked());
}

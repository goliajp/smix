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
pub(super) fn host(tag: &str, adb: &str) -> Host {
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

/// An adb that lists nothing.
pub(super) const NOTHING: &str = "devices*) echo 'List of devices attached'; exit 0;;";

pub(super) const REGISTER: [&str; 10] = [
    "sim", "register", "pixel", "--device", EMULATOR, "--kind", "emulator", "--avd", "made_up",
    "--json",
];

/// How often the list was asked for.
pub(super) fn looks(host: &Host) -> usize {
    let asked = host.asked();
    asked.iter().filter(|a| a.starts_with("devices")).count()
}

/// The command fails as this machine's, in adb's `words`.
pub(super) fn is_the_host_s(out: &Output, command: &str, words: &str) -> serde_json::Value {
    assert_eq!(out.status.code(), Some(1), "{}", text(out));
    let said = object(out, command);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    // a result read back says it in `why`, any other failure in `message`
    let sentence = said["why"].as_str().or(said["message"].as_str());
    assert!(sentence.is_some_and(|s| s.contains(words)), "{said}");
    said
}

#[test]
fn sim_list_ends_at_the_limit_keeps_the_simulators_and_says_the_android_devices_were_not_read() {
    let host = host("ran-out-list", STALLED);
    let began = Instant::now();
    let out = host.run(&["sim", "list", "--json"]);
    let took = began.elapsed();
    let said = is_the_host_s(&out, "sim list --json", RAN_OUT);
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
    is_the_host_s(&out, "sim register --json", RAN_OUT);
    assert_eq!(looks(&host), 1, "{:?}", host.asked());
    let recorded = host.run(&["sim", "list", "--registered", "--json"]);
    let recorded = object(&recorded, "sim list --registered --json");
    assert_eq!(recorded["devices"], serde_json::json!([]), "{recorded}");
}

/// A ledger of this machine's that names the emulator, so that what is here
/// is asked before the command begins.
pub(super) fn a_ledger_names_the_emulator(host: &Host) {
    let leases = host.machine.join("leases");
    std::fs::create_dir_all(&leases).expect("the temp dir is writable");
    let row = serde_json::json!({
        "deviceId": EMULATOR,
        "holder": {
            "pid": std::process::id(),
            "startedAt": "Thu Jan  1 00:00:00 1970",
            "cmd": "the test",
        },
        "acquiredAt": "2026-11-29T00:00:00+00:00",
        "heartbeatAt": "2026-11-29T00:00:00+00:00",
        "resources": [],
    });
    std::fs::write(leases.join(format!("{EMULATOR}.json")), row.to_string())
        .expect("the temp dir is writable");
}

/// `sim boot` of the emulator by `device`, whose adb now has the arm
/// `unread`: it fails in adb's `words` after one look and starts nothing.
pub(super) fn boot_ends_at_the_first_look(host: &Host, device: &str, unread: &str, words: &str) {
    host.emulator();
    let registered = host.run(&REGISTER);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    host.adb(unread);
    let before = looks(host);
    let out = host.run(&["sim", "boot", "--device", device, "--json"]);
    assert_eq!(
        host.asked_emulator(),
        Vec::<String>::new(),
        "an emulator was started beside one that may be running\n{}",
        text(&out)
    );
    let said = is_the_host_s(&out, "sim boot --json", words);
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|m| m.contains("whether") && m.contains(device)),
        "{said}"
    );
    assert_eq!(looks(host) - before, 1, "{:?}", host.asked());
}

#[test]
fn sim_boot_by_serial_ends_at_the_limit_and_starts_nothing() {
    let host = host("ran-out-boot", NOTHING);
    boot_ends_at_the_first_look(&host, EMULATOR, STALLED, RAN_OUT);
}

/// The boot that looked most often: for the ledgers, for what was left
/// behind, twice for the alias and once for its serial.
#[test]
fn sim_boot_by_alias_beside_a_ledger_waits_the_limit_out_once() {
    let host = host("ran-out-boot-alias", NOTHING);
    a_ledger_names_the_emulator(&host);
    let began = Instant::now();
    boot_ends_at_the_first_look(&host, "pixel", STALLED, RAN_OUT);
    let took = began.elapsed();
    assert!(took < 2 * SERVER_BOUND, "it took {took:?}");
}

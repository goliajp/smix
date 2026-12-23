//! An `adb devices` that ends in failure gave no list, and no command takes
//! that for a list with nothing in it. Each says it in adb's own words, as
//! it does for an adb that ran out of time. Only a machine with no adb has
//! no Android devices.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::an_adb_list_that_ran_out_is_not_an_empty_one::{
    NOTHING, REGISTER, a_ledger_names_the_emulator, boot_ends_at_the_first_look, host,
    is_the_host_s, looks,
};
use super::every_command_answers_in_json::{EMULATOR, executable};

/// What adb says when it has no server to ask.
const WORDS: &str = "cannot connect to daemon";

const FAILS: &str = "devices*) echo 'adb: cannot connect to daemon' >&2; exit 1;;";

#[test]
fn every_command_that_needs_the_list_fails_as_the_host_s() {
    let commands: [&[&str]; 8] = [
        &["sim", "list"],
        &[
            "sim",
            "register",
            "other",
            "--device",
            "emulator-5996",
            "--kind",
            "emulator",
            "--avd",
            "made_up",
        ],
        &["sim", "resolve", "--device", "pixel"],
        &["sim", "shutdown", "--device", "pixel"],
        &["sim", "terminate", "--app", APP, "--device", "pixel"],
        &[
            "runner",
            "up",
            "--app",
            APP,
            "--device",
            EMULATOR,
            "--runner-port",
            "9",
        ],
        &[
            "runner",
            "up",
            "--app",
            APP,
            "--device",
            "pixel",
            "--runner-port",
            "9",
        ],
        // nobody registered it: what it is, is adb's to say
        &[
            "tap",
            "--id",
            "made-up",
            "--device",
            "emulator-5994",
            "--runner-port",
            "9",
        ],
    ];
    let mut ran = 0;
    for command in commands {
        let host = host("failed-list", NOTHING);
        let registered = host.run(&REGISTER);
        assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
        host.adb(FAILS);
        let before = looks(&host);
        let mut line = command.to_vec();
        line.push("--json");
        let out = host.run(&line);
        is_the_host_s(&out, &line.join(" "), WORDS);
        assert_eq!(looks(&host) - before, 1, "{line:?}: {:?}", host.asked());
        ran += 1;
    }
    assert_eq!(ran, 8);
}

/// Without an answer about the alias the port its runner is on is not
/// guessed from the registry.
#[test]
fn a_verb_on_an_alias_whose_serial_was_not_read_dials_nothing() {
    let host = host("failed-alias", NOTHING);
    let mut register = REGISTER.to_vec();
    register.extend(["--runner-port", "9"]);
    let registered = host.run(&register);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    host.adb(FAILS);
    let out = host.run(&[
        "tap",
        "--id",
        "made-up",
        "--device",
        "pixel",
        "--json",
        "--runner-port",
        "9",
    ]);
    is_the_host_s(&out, "tap --json", WORDS);
}

#[test]
fn sim_boot_fails_after_one_look_and_starts_nothing() {
    let mut booted = 0;
    for device in [EMULATOR, "pixel"] {
        for ledger in [false, true] {
            let host = host("failed-boot", NOTHING);
            if ledger {
                a_ledger_names_the_emulator(&host);
            }
            boot_ends_at_the_first_look(&host, device, FAILS, WORDS);
            booted += 1;
        }
    }
    assert_eq!(booted, 4);
}

#[test]
fn status_fails_and_doctor_calls_the_running_devices_not_read() {
    let host = host("failed-status", FAILS);
    let out = host.run(&["status", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "status --json");
    let unread = said["unreadable"].as_array().expect("a list");
    assert_eq!(unread.len(), 1, "{said}");
    assert_eq!(unread[0]["cause"], "host", "{said}");
    let why = unread[0]["message"].as_str().expect("a sentence");
    assert!(
        why.contains("which emulators run here") && why.contains(WORDS),
        "{why}"
    );

    let out = host.run(&["doctor", "--json", "--runner-port", "9"]);
    let said = object(&out, "doctor --json");
    let check = outside_smix(&said);
    assert_eq!(check["status"], "skipped", "{said}");
    assert!(
        check["detail"].as_str().is_some_and(|d| d.contains(WORDS)),
        "{said}"
    );
}

fn outside_smix(doctor: &serde_json::Value) -> &serde_json::Value {
    let checks = doctor["checks"].as_array().expect("checks");
    let check = checks.iter().find(|c| c["id"] == "devices-outside-smix");
    check.expect("the check is there")
}

/// The ledgers are compared with what is here before a `sim` command; what
/// adb did not list is said as not checked.
#[test]
fn a_ledger_that_could_not_be_compared_is_said() {
    let host = host("failed-ledger", FAILS);
    a_ledger_names_the_emulator(&host);
    let out = host.run(&["sim", "list", "--registered"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let part = "could not check whether the Android devices this machine has ledgers for";
    assert_eq!(said.matches(part).count(), 1, "{said}");
    assert!(said.contains(WORDS), "{said}");
}

/// The file smix takes for its adb cannot be run for want of its
/// interpreter: the system's answer is the one for no adb at all.
fn without_adb(host: &Host) {
    let adb = host.dir.path().join("sdk/platform-tools/adb");
    executable(&adb, "#!/made-up/no-such-interpreter\n");
}

#[test]
fn a_machine_with_no_adb_has_no_android_devices() {
    let host = host("no-adb", NOTHING);
    let registered = host.run(&REGISTER);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    a_ledger_names_the_emulator(&host);
    without_adb(&host);
    for command in [&["sim", "list", "--json"][..], &["status", "--json"]] {
        let out = host.run(command);
        let said = object(&out, &command.join(" "));
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        assert_eq!(said["ok"], true, "{said}");
        assert!(
            !text(&out).contains("could not check whether"),
            "{}",
            text(&out)
        );
    }
    let out = host.run(&["sim", "resolve", "--device", "pixel", "--json"]);
    let said = object(&out, "sim resolve --json");
    assert_eq!(said["cause"], "device", "{said}");
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|m| m.contains("which is not running")),
        "{said}"
    );
}

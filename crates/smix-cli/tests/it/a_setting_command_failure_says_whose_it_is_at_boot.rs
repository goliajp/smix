//! The same for the commands that start, stop and erase a device.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_setting_command_failure_says_whose_it_is::{drive, row};
use super::every_command_answers_in_json::EMULATOR;

#[test]
fn a_boot_shutdown_or_erase_that_is_refused_says_whose_failure_it_is() {
    let rows = [
        row(
            "sim_shutdown.rs:shutdown, an emulator this machine has no record of booting",
            &["sim", "shutdown", "--device", EMULATOR],
            "",
            "host",
            format!(
                "{EMULATOR} is running and this machine's ledger has no record of smix \
                 booting it — whoever booted it stops it.\n\
                 \x20 if it is yours and you started it by hand, stop it the same way\n\
                 \x20 if it should be smix's, start it with `smix sim boot --device {EMULATOR}` \
                 and the ledger will say so"
            ),
        ),
        row(
            "sim_guard.rs:guard_sim_verb, a verb with no path to this kind of device",
            &["sim", "erase", "--device", EMULATOR],
            "",
            "flow",
            format!(
                "{EMULATOR} cannot do this: smix erases a simulator through simctl, and is not \
                 wired to wipe an emulator's data\n\
                 Instead: wipe it in Android Studio's Device Manager; one `smix sim create` made \
                 can be shut down, deleted with `smix sim delete` and made again"
            ),
        ),
        row(
            "boot_unlock.rs:credential, a credential that cannot be typed",
            &[
                "sim",
                "boot",
                "--device",
                EMULATOR,
                "--unlock-pin",
                "13\t57",
            ],
            "",
            "flow",
            "the unlock credential (--unlock-pin or SMIX_UNLOCK_PIN) must be 1–16 \
             printable ASCII characters; what was given is not, and is not shown here",
        ),
        row(
            "boot_cold.rs:boot_refusal, a cold boot of an emulator that is running",
            &["sim", "boot", "--device", EMULATOR, "--cold"],
            "",
            "device",
            format!(
                "{EMULATOR} is already running, so there is no boot to make cold. Stop it \
                 first — `smix sim shutdown --device {EMULATOR}` — then `smix sim boot \
                 --device {EMULATOR} --cold`."
            ),
        ),
    ];
    let driven = drive("power-failure", &rows);
    assert_eq!(driven, rows.len());
    assert_eq!(driven, 4);
}

/// A boot that is not said prints its own result, with the reason under
/// `why`: an emulator found running that gives no boot id is the device's.
#[test]
fn a_boot_that_is_not_said_says_whose_failure_it_is() {
    let host = Host::with_adb("boot-not-said", &listed());
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix sim boot --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    let why = format!("{EMULATOR} is listed by adb and gave no boot id when asked");
    assert_eq!(said["why"], why.as_str(), "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&format!("error: {why}")), "{stderr}");
    assert_eq!(said["cause"], "device", "{said}");
}

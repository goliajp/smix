//! The same for the commands that start, stop and erase a device.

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
                "{EMULATOR} is an Android emulator, and this command has no path to it.\n\
                 It works on: an iOS Simulator."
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
                "13 57;x",
            ],
            "",
            "flow",
            "the unlock credential (--unlock-pin or SMIX_UNLOCK_PIN) must be 1–16 ASCII \
             letters or digits; what was given is not, and is not shown here",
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

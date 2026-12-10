//! The same for `sim settings` past its words: this machine's defaults,
//! and what an emulator refuses before anything is changed.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_setting_command_failure_says_whose_it_is::{drive, row};
use super::a_setting_command_failure_says_whose_it_is_made::refused;
use super::every_command_answers_in_json::EMULATOR;

#[test]
fn a_settings_command_the_caller_wrote_wrong_is_the_caller_s() {
    let rows = [
        row(
            "settings_cmd/mod.rs:run, no device, no --default and no --list",
            &["sim", "settings"],
            "",
            "flow",
            "name a device with --device, or pass --default or --list",
        ),
        row(
            "settings_cmd/defaults.rs:run, a default that is not name=value",
            &["sim", "settings", "--default", "nonsense"],
            "",
            "flow",
            "\"nonsense\": expected name=value",
        ),
        row(
            "settings_cmd/defaults.rs:run, a default for a setting there is none of",
            &["sim", "settings", "--default", "nonsense=1"],
            "",
            "flow",
            "no setting named \"nonsense\"",
        ),
        row(
            "settings_cmd/defaults.rs:run, a default neither platform takes",
            &["sim", "settings", "--default", "airplane-mode=purple"],
            "",
            "flow",
            "airplane-mode: expected on or off, got \"purple\"",
        ),
        row(
            "settings_cmd/android.rs:read, adb answers the network status with nothing read",
            &["sim", "settings", "--device", EMULATOR],
            "",
            "smix",
            "adb emu network status returned malformed output: ",
        ),
    ];
    let driven = drive("settings-failure", &rows);
    assert_eq!(driven, rows.len());
    assert_eq!(driven, 5);
}

#[test]
fn a_default_that_cannot_be_kept_or_read_says_whose_failure_it_is() {
    let mut driven = 0;
    let mut wrong = Vec::new();

    // the one setting that is never a default: the caller asked for it
    let host = Host::with_adb("defaults-not-kept", &listed());
    refused(
        &host,
        &["sim", "settings", "--default", "hardware-keyboard=on"],
        "hardware-keyboard is not kept as a default: ",
        "flow",
        &mut wrong,
    );
    driven += 1;

    // the file of defaults is there and is not one: this machine's
    let file = host.machine.join("device-defaults.json");
    std::fs::write(&file, "{ not defaults").expect("writable");
    refused(
        &host,
        &["sim", "settings", "--default"],
        &format!("{}: ", file.display()),
        "host",
        &mut wrong,
    );
    driven += 1;

    assert_eq!(wrong, Vec::<String>::new(), "whose failure each is");
    assert_eq!(driven, 2);
}

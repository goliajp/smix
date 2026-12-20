//! The boot that runs under `SMIX_BOOT_LOCK` is started by smix, so its
//! `--unlock-pin` would stand in the lock's argument list and in its own
//! for as long as the boot takes: it is handed over in `SMIX_UNLOCK_PIN`.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::simulator;
use super::every_command_answers_in_json::{EMULATOR, executable};

#[test]
fn the_lock_s_arguments_do_not_hold_the_credential() {
    let host = Host::with_adb(
        "lock-and-credential",
        "devices*) echo 'List of devices attached'; exit 0;;",
    );
    host.xcrun(&simulator(&host));
    let (given, by_name) = (host.at("given"), host.at("by-name"));
    let lock = host.dir.path().join("lock");
    executable(
        &lock,
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$@\" > '{given}'\n\
             printf '%s' \"$SMIX_UNLOCK_PIN\" > '{by_name}'\n\
             exit 7\n"
        ),
    );
    // it begins with a dash and has a space: the line is taken apart by
    // argument, not by word
    let credential = "--Se cret9!";
    let glued = format!("--unlock-pin={credential}");
    for typed in [&["--unlock-pin", credential][..], &[&glued]] {
        let _ = std::fs::remove_file(&given);
        let line = ["sim", "boot", "--device", EMULATOR, "--wait-ms", "5"];
        let out = host
            .command(&[&line, typed].concat())
            .env("SMIX_BOOT_LOCK", &lock)
            .output()
            .expect("smix runs");
        let args = std::fs::read_to_string(&given)
            .unwrap_or_else(|e| panic!("the lock was not run ({e}): {}", text(&out)));
        assert!(args.contains(EMULATOR), "{args}");
        assert!(
            !args.contains("cret9!") && !args.contains("unlock-pin"),
            "{typed:?}: {args}"
        );
        assert_eq!(std::fs::read_to_string(&by_name).unwrap(), credential);
        assert!(!text(&out).contains("cret9!"), "{}", text(&out));
    }
}

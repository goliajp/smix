//! Turning a device on: `smix sim boot`, one row a place a sentence is
//! built. No row boots a device that is there to weigh: such a boot is
//! weighed against the memory this machine has free, which a test does not set.

use super::a_device_change_is_read_back::Host;
use super::a_device_command_failure_says_whose_it_is::{Driven, Row, drive};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::EMULATOR;

const NOTHING_LISTED: &str = "devices*) echo 'List of devices attached'; exit 0;;";
const BOOT: [&str; 5] = ["sim", "boot", "--device", EMULATOR, "--json"];

/// A host with these AVDs on it, no emulator running, and a simctl of its
/// own to list simulators.
fn with_avds(tag: &str, avds: &[&str]) -> Host {
    let host = Host::with_adb(tag, NOTHING_LISTED);
    host.xcrun(&simulator(&host));
    let home = host.dir.path().join("avd");
    std::fs::create_dir_all(&home).expect("mkdir");
    for avd in avds {
        std::fs::write(home.join(format!("{avd}.ini")), "").expect("write");
    }
    host
}

fn registered(host: &Host, alias: &str, avd: &str) {
    let line = ["sim", "register", alias, "--device", EMULATOR];
    let out = host.run(&[&line[..], &["--kind", "emulator", "--avd", avd]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

fn a_port_with_no_avd_on_record() -> Driven {
    let host = with_avds("whose-boot-no-avd", &[]);
    Driven {
        out: host.run(&BOOT),
        said: format!(
            "{EMULATOR} has no AVD name on record, so there is nothing to start. Register it \
             once while it is running — `smix sim register <alias> --device {EMULATOR} --kind \
             emulator` — and the name is kept."
        ),
    }
}

fn a_port_two_avds_are_registered_on() -> Driven {
    let host = with_avds("whose-boot-two-avds", &["avd-a", "avd-b"]);
    registered(&host, "emu-a", "avd-a");
    registered(&host, "emu-b", "avd-b");
    Driven {
        out: host.run(&BOOT),
        said: format!(
            "{EMULATOR} is a console port, not a device, and 2 AVDs are registered on it:\n  \
             emu-a → avd-a\n  emu-b → avd-b\nBoot the one you mean by its alias — `smix sim \
             boot --device <alias>` — so smix starts that AVD and not whichever row it reaches \
             first."
        ),
    }
}

fn a_lock_that_does_not_start() -> Driven {
    let host = with_avds("whose-boot-no-lock", &[]);
    let lock = host.at("no-such-lock");
    let mut smix = host.command(&BOOT);
    smix.env("SMIX_BOOT_LOCK", &lock);
    Driven {
        out: smix.output().expect("smix runs"),
        said: format!("SMIX_BOOT_LOCK ({lock}): No such file or directory (os error 2)"),
    }
}

fn a_simulator_gone_from_simctl_s_list() -> Driven {
    let host = with_avds("whose-boot-unlisted", &[]);
    let out = host.run(&["sim", "register", "sim", "--device", SIMULATOR]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    std::fs::write(host.at("unlisted"), "").expect("write");
    Driven {
        out: host.run(&["sim", "boot", "--device", "sim", "--json"]),
        said: format!(
            "whether {SIMULATOR} was already on could not be read (device missing from the \
             simulator list), so it was not booted: booted now it would be recorded as smix's, \
             and a later teardown would shut down a device somebody else turned on. `xcrun \
             simctl list devices` shows its state"
        ),
    }
}

const POWER: [Row; 4] = [
    Row {
        origin: "boot_avd.rs:avd_to_start, a port with no AVD on record",
        cause: "flow",
        drive: a_port_with_no_avd_on_record,
    },
    Row {
        origin: "boot_avd.rs:avd_to_start, a port with several AVDs",
        cause: "flow",
        drive: a_port_two_avds_are_registered_on,
    },
    Row {
        origin: "boot_lock.rs:boot_under_lock, the lock does not start",
        cause: "host",
        drive: a_lock_that_does_not_start,
    },
    Row {
        origin: "cmd/sim_power.rs:boot_sim, a simulator gone from simctl's list",
        cause: "device",
        drive: a_simulator_gone_from_simctl_s_list,
    },
];

#[test]
fn a_failed_boot_says_whose_failure_it_is() {
    assert_eq!(drive(&POWER), POWER.len());
    assert_eq!(POWER.len(), 4);
}

//! What smix knows of a device before it drives one: resolving a name,
//! `smix sim list`, registering an emulator and `smix sim repair`, one row
//! a place a sentence is built.

use std::path::PathBuf;

use super::a_device_change_is_read_back::Host;
use super::a_device_command_failure_says_whose_it_is::{Driven, PHONE, Row, drive};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::EMULATOR;

const NOTHING_LISTED: &str = "devices*) echo 'List of devices attached'; exit 0;;";
const AVD: &str = "whose-avd";

fn done(host: &Host, line: &[&str]) {
    let out = host.run(line);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

fn no_place_for_the_registry() -> Driven {
    let host = Host::new("whose-no-registry");
    let mut smix = host.command(&["sim", "unregister", "made-up", "--json"]);
    smix.env_remove("SMIX_MACHINE_DIR")
        .env_remove("XDG_DATA_HOME")
        .env_remove("HOME");
    Driven {
        out: smix.output().expect("smix runs"),
        said: "no machine-level place to keep device records — neither HOME nor \
               XDG_DATA_HOME is set. Set SMIX_MACHINE_DIR, or point SMIX_SIMS_JSON at a registry."
            .into(),
    }
}

/// A host with an AVD on it and no emulator running.
fn with_an_avd(tag: &str) -> Host {
    let host = Host::with_adb(tag, NOTHING_LISTED);
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("mkdir");
    std::fs::write(avds.join(format!("{AVD}.ini")), "").expect("write");
    host
}

const REGISTER: [&str; 7] = [
    "sim", "register", "emu", "--device", EMULATOR, "--kind", "emulator",
];

fn an_emulator_alias_whose_avd_is_off() -> Driven {
    let host = with_an_avd("whose-avd-off");
    done(&host, &[&REGISTER[..], &["--avd", AVD]].concat());
    let line = ["sim", "terminate", "--device", "emu", "--app", "a.b"];
    Driven {
        out: host.run(&[&line[..], &["--json"]].concat()),
        said: format!(
            "emu names the AVD `{AVD}`, which is not running. \
             Start it with `smix sim boot --device emu`."
        ),
    }
}

fn an_avd_that_is_not_here() -> Driven {
    let host = with_an_avd("whose-no-such-avd");
    Driven {
        out: host.run(&[&REGISTER[..], &["--avd", "nope", "--json"]].concat()),
        said: format!(
            "there is no AVD named \"nope\" here (looked for nope.ini in {}). \
             `emulator -list-avds` names the ones there are.",
            host.at("avd")
        ),
    }
}

fn an_emulator_that_is_off_and_unnamed() -> Driven {
    let host = with_an_avd("whose-avd-unnamed");
    Driven {
        out: host.run(&[&REGISTER[..], &["--json"]].concat()),
        said: format!(
            "adb lists no running device {EMULATOR}, so nothing says which AVD it is. \
             Name it: --avd <AVD name> registers it while it is off, and \
             `smix sim boot --device <alias>` then starts that AVD on {EMULATOR}'s port."
        ),
    }
}

fn a_kept_prefix_that_does_not_read() -> Driven {
    let host = Host::new("whose-prefix-unread");
    let line = ["sim", "register", "phone", "--device", PHONE];
    let phone = ["--kind", "physical-ios", "--runner-bundle-prefix", "a.b"];
    done(&host, &[&line[..], &phone[..]].concat());
    let kept = host.machine.join("runner-bundle-prefix").join(PHONE);
    std::fs::write(&kept, "team").expect("write");
    let said = smix_lease::owners::runner_bundle_prefix::recorded(&host.machine, PHONE)
        .expect_err("one segment is no prefix")
        .to_string();
    Driven {
        out: host.run(&["sim", "list", "--registered", "--json"]),
        said,
    }
}

/// A host whose simctl lists one simulator, registered as `sim`, with a
/// poster store PosterBoard cannot load; and the simulator's data.
fn with_a_broken_store(tag: &str) -> (Host, PathBuf) {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    done(&host, &["sim", "register", "sim", "--device", SIMULATOR]);
    let data = host
        .machine
        .join("Library/Developer/CoreSimulator/Devices")
        .join(SIMULATOR)
        .join("data");
    let store = data.join("Library/Application Support/PRBPosterExtensionDataStore");
    let configuration = store.join("61/Extensions/a.poster/configurations/made-up");
    std::fs::create_dir_all(configuration).expect("mkdir");
    (host, data)
}

const REPAIR: [&str; 5] = ["sim", "repair", "--device", "sim", "--json"];

fn a_store_with_no_home_to_find_it_in() -> Driven {
    let (host, _) = with_a_broken_store("whose-repair-no-home");
    let mut smix = host.command(&REPAIR);
    smix.env_remove("HOME");
    Driven {
        out: smix.output().expect("smix runs"),
        said: "HOME is not set, so the simulator's data cannot be found".into(),
    }
}

fn a_store_of_a_simulator_simctl_does_not_list() -> Driven {
    let (host, _) = with_a_broken_store("whose-repair-unlisted");
    std::fs::write(host.at("unlisted"), "").expect("write");
    Driven {
        out: host.run(&REPAIR),
        said: format!("{SIMULATOR} is not a simulator on this Mac"),
    }
}

fn a_store_that_cannot_be_removed() -> Driven {
    let (host, data) = with_a_broken_store("whose-repair-kept");
    // a file where the directory beside the store would be: no mode stops
    // a root user
    let beside = data.join("Library/Application Support/com.apple.PosterKit");
    std::fs::write(&beside, "").expect("write");
    let refused = std::fs::remove_dir_all(&beside).expect_err("a file is no directory to remove");
    let out = host.run(&REPAIR);
    Driven {
        out,
        said: format!(
            "removing the store from {} failed: {refused}",
            data.display()
        ),
    }
}

fn a_store_of_a_simulator_smix_did_not_boot() -> Driven {
    let (host, _) = with_a_broken_store("whose-repair-not-ours");
    std::fs::write(host.at("on"), "").expect("write");
    Driven {
        out: host.run(&REPAIR),
        said: format!(
            "the store can only be rebuilt with the simulator off, and {SIMULATOR} is running \
             and this machine's ledger has no record of smix booting it — whoever booted it \
             stops it.\n  if it is yours and you started it by hand, stop it the same way\n  \
             if it should be smix's, start it with `smix sim boot --device {SIMULATOR}` and \
             the ledger will say so\n  once it is off, `smix sim repair --device {SIMULATOR}` \
             or `smix sim boot --device {SIMULATOR}` rebuilds it"
        ),
    }
}

const KNOWN: [Row; 9] = [
    Row {
        origin: "device_resolve.rs:registry_path",
        cause: "host",
        drive: no_place_for_the_registry,
    },
    Row {
        origin: "device_resolve/refusal.rs:emulator_address_refusal, not running",
        cause: "device",
        drive: an_emulator_alias_whose_avd_is_off,
    },
    Row {
        origin: "register_emulator.rs:avd_to_record, no such AVD",
        cause: "flow",
        drive: an_avd_that_is_not_here,
    },
    Row {
        origin: "register_emulator.rs:avd_to_record, off and unnamed",
        cause: "flow",
        drive: an_emulator_that_is_off_and_unnamed,
    },
    Row {
        origin: "sim_list.rs:cmd_sim_list_registered, the kept prefix",
        cause: "host",
        drive: a_kept_prefix_that_does_not_read,
    },
    Row {
        origin: "sim_repair.rs:repair, no HOME",
        cause: "host",
        drive: a_store_with_no_home_to_find_it_in,
    },
    Row {
        origin: "sim_repair.rs:repair, not in simctl's list",
        cause: "device",
        drive: a_store_of_a_simulator_simctl_does_not_list,
    },
    Row {
        origin: "sim_repair.rs:repair, the store's removal",
        cause: "host",
        drive: a_store_that_cannot_be_removed,
    },
    Row {
        origin: "sim_repair.rs:repair, a simulator smix did not boot",
        cause: "host",
        drive: a_store_of_a_simulator_smix_did_not_boot,
    },
];

#[test]
fn a_failed_command_about_a_known_device_says_whose_failure_it_is() {
    assert_eq!(drive(&KNOWN), KNOWN.len());
    assert_eq!(KNOWN.len(), 9);
}

//! An AVD whose emulator is on this machine and not answering adb is not
//! an AVD that is not running: only the second is told to start one.

use std::sync::atomic::Ordering::Relaxed;

use smix_simctl::registry::{EmulatorAddress, Unanswering};

use super::{Fake, host};

/// What the alias `pixel` (AVD `pixel_avd`, registered on emulator-6554)
/// is answered with.
fn pixel(fake: &Fake) -> EmulatorAddress {
    let h = host(fake);
    let sim = h.registered("pixel").expect("the registered emulator");
    h.emulator_address(sim).expect("adb gave its lists")
}

fn not_answering(seen: Unanswering) -> EmulatorAddress {
    EmulatorAddress::NotAnswering {
        avd: "pixel_avd".into(),
        seen,
    }
}

#[test]
fn an_emulator_adb_lists_as_offline_is_here_and_not_answering() {
    let fake = Fake {
        listed: vec![("emulator-6554", "offline", Some("pixel_avd"))],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Listed {
            serial: "emulator-6554".into(),
            state: "offline".into(),
        })
    );
}

/// A process table that was not read is no machine without this emulator.
#[test]
fn an_avd_is_not_called_off_when_the_process_table_was_not_read() {
    let fake = Fake {
        table_silent: true,
        ..Fake::default()
    };
    let h = host(&fake);
    let sim = h.registered("pixel").expect("the registered emulator");
    let why = h.emulator_address(sim).expect_err("it was not read");
    assert!(why.to_string().contains("no table"), "{why}");
}

#[test]
fn an_offline_row_that_names_no_avd_is_tied_to_it_by_the_emulator_process() {
    let fake = Fake {
        listed: vec![
            ("emulator-6560", "device", Some("other_avd")),
            ("emulator-6556", "offline", None),
        ],
        processes: vec![
            (7, "other_avd", Some("6560")),
            (4242, "pixel_avd", Some("6556")),
        ],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Listed {
            serial: "emulator-6556".into(),
            state: "offline".into(),
        })
    );
}

#[test]
fn an_emulator_that_did_not_say_its_avd_may_be_this_one() {
    let fake = Fake {
        listed: vec![("emulator-6556", "device", None)],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Unnamed {
            serial: "emulator-6556".into(),
            state: "device".into(),
            pid: None,
            unread: Some(format!(
                "the console of emulator-6556 did not answer `emu avd name` within {}s",
                smix_adb::AVD_NAME_BOUND.as_secs()
            )),
        })
    );
}

#[test]
fn an_offline_row_this_avd_s_process_did_not_take_is_not_said_to_be_its_emulator() {
    let fake = Fake {
        listed: vec![("emulator-6556", "offline", None)],
        processes: vec![(4242, "pixel_avd", Some("6554"))],
        ..Fake::default()
    };
    // the process is this AVD's and adb lists nothing on its port
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Unlisted {
            pid: 4242,
            serial: Some("emulator-6554".into()),
        })
    );
    // no process at all: the row may be any AVD's, and is said as that
    let fake = Fake {
        listed: vec![("emulator-6556", "offline", None)],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Unnamed {
            serial: "emulator-6556".into(),
            state: "offline".into(),
            pid: None,
            unread: Some(format!(
                "the console of emulator-6556 did not answer `emu avd name` within {}s",
                smix_adb::AVD_NAME_BOUND.as_secs()
            )),
        })
    );
}

#[test]
fn a_ready_row_that_names_no_avd_is_not_addressed_on_the_word_of_a_command_line() {
    // the process started for this AVD took the port, and the emulator
    // itself did not say which AVD it runs: not an address
    let fake = Fake {
        listed: vec![("emulator-6556", "device", None)],
        processes: vec![(4242, "pixel_avd", Some("6556"))],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Unnamed {
            serial: "emulator-6556".into(),
            state: "device".into(),
            pid: Some(4242),
            unread: Some(format!(
                "the console of emulator-6556 did not answer `emu avd name` within {}s",
                smix_adb::AVD_NAME_BOUND.as_secs()
            )),
        })
    );
}

#[test]
fn a_live_emulator_process_adb_does_not_list_is_named_by_its_pid() {
    let fake = Fake {
        processes: vec![(4242, "pixel_avd", Some("6554"))],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        not_answering(Unanswering::Unlisted {
            pid: 4242,
            serial: Some("emulator-6554".into()),
        })
    );
}

#[test]
fn an_avd_with_no_emulator_here_is_not_running() {
    let absent = EmulatorAddress::NotRunning {
        avd: "pixel_avd".into(),
        slot_now: None,
    };
    assert_eq!(pixel(&Fake::default()), absent);
    // another AVD's emulator, offline and named, and its process: not ours
    let fake = Fake {
        listed: vec![("emulator-6560", "offline", Some("other_avd"))],
        processes: vec![(7, "other_avd", Some("6560"))],
        ..Fake::default()
    };
    assert_eq!(pixel(&fake), absent);
    assert_eq!(fake.asked_listed.load(Relaxed), 1);
}

#[test]
fn an_emulator_ready_by_the_second_look_is_addressed() {
    // not among the running ones at the first look, `device` and named
    // at the second: it came up in between
    let fake = Fake {
        listed: vec![("emulator-6556", "device", Some("pixel_avd"))],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&fake),
        EmulatorAddress::MovedTo {
            serial: "emulator-6556".into(),
            recorded: "emulator-6554".into(),
        }
    );
}

#[test]
fn the_second_look_is_taken_once_and_only_for_an_avd_that_is_not_running() {
    let running = Fake {
        live: vec![("emulator-6554", "pixel_avd")],
        listed: vec![("emulator-6554", "offline", Some("pixel_avd"))],
        ..Fake::default()
    };
    assert_eq!(
        pixel(&running),
        EmulatorAddress::At {
            serial: "emulator-6554".into()
        }
    );
    assert_eq!(running.asked_listed.load(Relaxed), 0);

    let offline = Fake {
        listed: vec![("emulator-6554", "offline", Some("pixel_avd"))],
        ..Fake::default()
    };
    let h = host(&offline);
    let sim = h.registered("pixel").expect("the registered emulator");
    assert_eq!(
        h.emulator_address(sim).expect("read"),
        h.emulator_address(sim).expect("read")
    );
    assert_eq!(offline.asked_listed.load(Relaxed), 1);
}

#[test]
fn a_runner_recorded_on_the_serial_of_an_emulator_not_answering_is_not_dialed() {
    let t = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(t.path());
    let runner = smix_lease::Resource::Runner {
        port: 22400,
        proc: smix_lease::store::identify_self(),
        bundle: None,
        log: None,
    };
    smix_lease::store::add_resource(&leases, "emulator-6554", runner).expect("live runner");
    // the process of this AVD is alive on 6554 and adb lists nothing
    let away = Fake {
        processes: vec![(4242, "pixel_avd", Some("6554"))],
        ..Fake::default()
    };
    let h = super::Host::with(super::registry(), Some(leases.clone()), &away);
    assert_eq!(h.recorded_runner_port("pixel").unwrap(), None);
    // the same ledger, the emulator answering: the runner is read from it
    let back = Fake {
        live: vec![("emulator-6554", "pixel_avd")],
        ..Fake::default()
    };
    let h = super::Host::with(super::registry(), Some(leases), &back);
    assert_eq!(h.recorded_runner_port("pixel").unwrap(), Some(22400));
}

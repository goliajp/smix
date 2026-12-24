//! An emulator adb does not list can still be running: it hangs before its
//! first answer, or on its way out after `emu kill`. "Off" is said of one
//! only when its process is not there, and only the process this machine's
//! ledger says smix started is ended.
//!
//! Each run here that finds the process waits the real 30 s for it.

use super::a_device_change_is_read_back::{Host, result};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::an_emulator_adb_does_not_list::{Away, launcher, nothing_listed};
use super::every_command_answers_in_json::executable;
use std::time::Duration;

/// adb lists the serial until `emu kill`, which its emulator does not heed.
fn leaves_adb_and_stays(host: &Host, serial: &str) -> String {
    let killed = host.at("killed");
    format!(
        "devices*) echo 'List of devices attached'; \
         [ -e '{killed}' ] || echo '{serial}\tdevice'; exit 0;;\n\
         *emu\\ kill*) touch '{killed}'; exit 0;;"
    )
}

fn shutdown(away: &Away) -> std::process::Output {
    away.run(&["sim", "shutdown", "--device", &away.serial, "--json"])
}

fn ended_by_its_process(away: &mut Away) {
    away.booted_by_smix(Some(away.process()));
    let pid = away.pid();
    let out = shutdown(away);
    assert!(
        !away.emulator_runs(),
        "the process is still running after a shutdown that said: {}",
        text(&out)
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(!away.says_smix_booted_it(), "{}", text(&out));
    let said = result(&out, "smix sim shutdown --json");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "endedBy": "process", "pid": pid, "snapshotSaved": false }),
        "{said}"
    );
}

/// `out` failed, naming the process, and nothing was ended or forgotten.
fn refused_and_kept(away: &mut Away, out: &std::process::Output) {
    let pid = away.pid();
    assert_eq!(out.status.code(), Some(1), "{}", text(out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("pid {pid}")) && stderr.contains("so nothing was ended"),
        "{stderr}"
    );
    assert!(!text(out).contains("already shut down"), "{}", text(out));
    assert!(
        away.emulator_runs(),
        "a process smix has no record of ended"
    );
    assert!(away.says_smix_booted_it(), "the boot record was dropped");
}

#[test]
fn a_shutdown_by_serial_ends_the_recorded_process_adb_does_not_list() {
    let mut away = Away::new("serial-ended", 6122, nothing_listed);
    ended_by_its_process(&mut away);
}

#[test]
fn a_shutdown_by_serial_of_an_unrecorded_process_fails_and_keeps_the_record() {
    let mut away = Away::new("serial-kept", 6124, nothing_listed);
    away.booted_by_smix(None);
    let out = shutdown(&away);
    refused_and_kept(&mut away, &out);
    assert_eq!(object(&out, "smix sim shutdown --json")["cause"], "host");
}

#[test]
fn a_process_that_started_at_another_time_than_the_one_recorded_is_left() {
    let mut away = Away::new("serial-reused", 6126, nothing_listed);
    let mut recorded = away.process();
    recorded.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(recorded));
    let out = shutdown(&away);
    refused_and_kept(&mut away, &out);
}

#[test]
fn an_emulator_that_leaves_adb_and_stays_is_ended_by_its_process() {
    let mut away = Away::new("stays-ended", 6128, leaves_adb_and_stays);
    ended_by_its_process(&mut away);
    let kill = format!("-s {} emu kill", away.serial);
    assert!(away.host.asked().contains(&kill), "{:?}", away.host.asked());
}

#[test]
fn an_emulator_that_leaves_adb_and_is_not_on_record_is_not_called_off() {
    let mut away = Away::new("stays-kept", 6130, leaves_adb_and_stays);
    away.booted_by_smix(None);
    let out = shutdown(&away);
    refused_and_kept(&mut away, &out);
}

/// smix's emulator has quit and another is on its port: no command that turns
/// off what smix booted turns that one off, and the old record can be cleared.
#[test]
fn an_emulator_that_took_the_port_of_one_that_quit_is_left_alone() {
    let listed = |_: &Host, serial: &str| {
        format!("devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;")
    };
    let mut away = Away::new("port-taken", 6146, listed);
    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(quit));
    let out = shutdown(&away);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("is another, which was left alone"), "{said}");
    assert!(said.contains("smix lease clear --device"), "{said}");

    a_supervisor_that_has_ended(&away);
    let out = away.run(&["lease", "reconcile", "--device", &away.serial]);
    let said = text(&out);
    assert!(said.contains("is another, which was left alone"), "{said}");

    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(quit));
    let out = away.run(&["lease", "clear", "--device", &away.serial]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(!away.says_smix_booted_it());
    assert!(away.emulator_runs());
    let asked = away.host.asked();
    assert!(!asked.iter().any(|l| l.contains("emu kill")), "{asked:?}");
}

/// What a run changed on the emulator there now is kept: its record is the
/// only one of how to put it back.
#[test]
fn a_clear_keeps_what_a_run_left_on_the_emulator_that_took_the_port() {
    let listed = |_: &Host, serial: &str| {
        format!("devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;")
    };
    let away = Away::new("port-taken-route", 6148, listed);
    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(quit));
    let leases = smix_lease::store::LeaseDir::at(away.host.machine.join("leases"));
    of_another_avd(&away, &leases);
    smix_lease::store::record_reverse(&leases, &away.serial, &away.serial, 28_099, 28_099)
        .expect("a route");
    let out = away.run(&["lease", "clear", "--device", &away.serial]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("is not the emulator recorded there"),
        "{said}"
    );
    assert!(away.says_smix_booted_it(), "{said}");
}

/// The emulator the ledger names is of another AVD than the one there now.
fn of_another_avd(away: &Away, leases: &smix_lease::store::LeaseDir) {
    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    let row = smix_lease::Resource::Emulator {
        avd: "one-that-quit".into(),
        console_log: None,
        proc: Some(quit),
    };
    smix_lease::store::add_resource(leases, &away.serial, row).expect("the ledger is writable");
}

/// An emulator that took the port of one smix booted, which had quit with a
/// setting changed. Nothing has touched the ledger for a long time.
fn after_a_changed_setting(tag: &str, port: u16) -> (Away, smix_lease::store::LeaseDir) {
    let listed = |_: &Host, serial: &str| {
        format!(
            "devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;\n\
             *getprop\\ sys.boot_completed*) echo 1; exit 0;;\n\
             *uimode*) echo 'Night mode: no'; exit 0;;"
        )
    };
    let away = Away::new(tag, port, listed);
    // `smix down` names the runners of the tests beside this one
    let bin = away.host.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    executable(&bin.join("pgrep"), "#!/bin/sh\nexit 1\n");
    let leases = smix_lease::store::LeaseDir::at(away.host.machine.join("leases"));
    let change = smix_lease::environment::EnvChange {
        setting: "appearance".into(),
        before: "no".into(),
        app: None,
    };
    smix_lease::environment::record(&leases, &away.serial, change).expect("a setting");
    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(quit));
    let mut lease = smix_lease::store::read(&leases, &away.serial)
        .expect("read")
        .expect("a ledger");
    lease.heartbeat_at = "2026-01-01T00:00:00Z".into();
    smix_lease::store::write(&leases, &lease).expect("the ledger is writable");
    smix_lease::owners::note(
        &leases,
        &away.serial,
        "environment",
        "task-a",
        "2026-01-01T00:00:00Z",
    )
    .expect("an owner");
    (away, leases)
}

/// Whichever command meets the setting first puts it on no other AVD, says
/// what it was, and is not stopped by it.
#[test]
fn a_setting_of_one_that_quit_is_not_put_on_the_emulator_that_took_the_port() {
    let was = "Before that run: appearance was \"no\"";
    let mut port = 6152;
    for (line, code, says, kept) in [
        // it judges whose emulator is there, then gets no boot id from adb
        (&["sim", "boot", "--device"][..], 1, was, 0),
        (
            &["lease", "clear", "--device"],
            1,
            "is not the emulator recorded there",
            1,
        ),
        (&["cleanup", "--orphans", "--dry-run"], 0, was, 1),
        (&["cleanup", "--orphans"], 0, was, 0),
        (&["cleanup", "--owner", "task-a"], 0, was, 0),
        (&["lease", "reconcile", "--device"], 0, was, 0),
        (&["down"], 0, was, 0),
    ] {
        let (mut away, leases) = after_a_changed_setting(&format!("setting-{port}"), port);
        port += 2;
        of_another_avd(&away, &leases);
        let serial = away.serial.clone();
        let mut line = line.to_vec();
        if line.last() == Some(&"--device") {
            line.push(&serial);
        }
        // a device with no more than a boot and settings is no reconcile's
        if line.contains(&"reconcile") {
            a_supervisor_that_has_ended(&away);
        }
        let out = away.run(&line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(code), "{line:?}: {said}");
        assert!(said.contains(says), "{line:?}: {said}");
        let left = smix_lease::environment::recorded(&leases, &away.serial).expect("read");
        assert_eq!(left.len(), kept, "{line:?}: {said}");
        assert!(away.emulator_runs(), "{line:?}: {said}");
        let asked = away.host.asked();
        assert!(
            !asked.iter().any(|l| l.contains("uimode")),
            "{line:?}: {asked:?}"
        );
    }
    assert_eq!(port, 6166);
}

/// A run that changes a setting on the emulator that took the port writes it
/// down for that one, and no command takes the emulator for smix's after it.
#[test]
fn a_setting_changed_on_the_one_that_took_the_port_is_that_one_s() {
    let (away, leases) = after_a_changed_setting("setting-named", 6170);
    of_another_avd(&away, &leases);
    let named = |serial: &str| smix_target::environment::name_the_one_there(serial, &leases);
    let said = named(&away.serial).expect("both are read");
    let said = said.expect("the one that quit had a setting");
    assert!(said.contains("appearance was \"no\""), "{said}");
    let left = smix_lease::environment::recorded(&leases, &away.serial).expect("read");
    assert!(left.is_empty() && !away.says_smix_booted_it(), "{left:?}");
    let now = smix_target::environment::another_avd(&away.serial, &leases);
    assert_eq!(now, Ok(None));
    assert_eq!(named(&away.serial), Ok(None));

    // a ledger that names no AVD gets the one that is there
    smix_lease::store::remove(&leases, &away.serial).expect("no ledger");
    assert_eq!(named(&away.serial), Ok(None));
    let lease = smix_lease::store::read(&leases, &away.serial).expect("read");
    let lease = lease.expect("a ledger");
    let avd = lease.known_resources().find_map(|r| match r {
        smix_lease::Resource::Emulator { avd, .. } => Some(avd.as_str()),
        _ => None,
    });
    assert_eq!(avd, Some(away.avd.as_str()));
}

/// Its settings are on its disk, so they are put back on the AVD that was
/// started again.
#[test]
fn a_setting_is_put_back_on_the_same_avd_started_again() {
    let (mut away, leases) = after_a_changed_setting("setting-same", 6168);
    let out = away.run(&["cleanup", "--orphans"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("1 setting(s) put back"), "{said}");
    let left = smix_lease::environment::recorded(&leases, &away.serial).expect("read");
    assert_eq!(left.len(), 0, "{said}");
    assert!(away.emulator_runs(), "{said}");
    let asked = away.host.asked();
    assert!(asked.iter().any(|l| l.contains("uimode")), "{asked:?}");
}

/// A boot that finds another emulator on the port of one that quit does not
/// call it smix's, and `down` leaves it on.
#[test]
fn a_boot_and_a_down_leave_an_emulator_that_took_the_port_as_it_is() {
    let listed = |_: &Host, serial: &str| {
        format!(
            "devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;\n\
             *getprop\\ sys.boot_completed*) echo 1; exit 0;;"
        )
    };
    let mut away = Away::new("port-taken-boot", 6150, listed);
    let mut quit = away.process();
    quit.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(quit.clone()));
    let out = away.run(&["down"]);
    let said = text(&out);
    assert!(said.contains("is another, which was left alone"), "{said}");
    assert!(said.contains("=== 6. residue report ==="), "{said}");
    assert!(
        away.emulator_runs() && !away.says_smix_booted_it(),
        "{said}"
    );
    away.booted_by_smix(Some(quit));
    let out = away.run(&["sim", "boot", "--device", &away.serial]);
    assert!(!away.says_smix_booted_it(), "{}", text(&out));
    assert!(away.emulator_runs());
    let asked = away.host.asked();
    assert!(!asked.iter().any(|l| l.contains("emu kill")), "{asked:?}");
}

#[test]
fn a_boot_by_serial_does_not_start_a_second_emulator_on_the_port() {
    let mut away = Away::new("serial-second", 6132, nothing_listed);
    launcher(&away.host);
    let out = away.run(&["sim", "boot", "--device", &away.serial, "--json"]);
    assert!(
        !std::path::Path::new(&away.host.at("started")).exists(),
        "a second emulator was started on the port of one that runs: {}",
        text(&out)
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("pid {}", away.pid()))
            && stderr.contains("did not start a second emulator"),
        "{stderr}"
    );
    assert!(away.emulator_runs());
}

/// What a session that ended left beside the emulator, which has its ledger
/// settled: without one the ledger is only of a device left on.
fn a_supervisor_that_has_ended(away: &Away) {
    let mut proc = away.process();
    proc.started_at = "a supervisor that has ended".into();
    let leases = smix_lease::store::LeaseDir::at(away.host.machine.join("leases"));
    let row = smix_lease::Resource::Supervisor { proc: proc.clone() };
    smix_lease::store::add_resource(&leases, &away.serial, row).expect("the ledger is writable");
    smix_lease::store::set_holder(&leases, &away.serial, proc).expect("the ledger is writable");
}

#[test]
fn a_reconcile_ends_the_recorded_process_and_clears_the_ledger() {
    let mut away = Away::new("reconciled", 6134, nothing_listed);
    away.booted_by_smix(Some(away.process()));
    a_supervisor_that_has_ended(&away);
    let out = away.run(&["lease", "reconcile", "--device", &away.serial]);
    assert!(!away.emulator_runs(), "{}", text(&out));
    assert!(!away.says_smix_booted_it(), "{}", text(&out));
    assert!(text(&out).contains("ledger cleared"), "{}", text(&out));
}

#[test]
fn a_reconcile_keeps_the_ledger_of_an_emulator_it_cannot_end() {
    let mut away = Away::new("reconcile-kept", 6136, nothing_listed);
    away.booted_by_smix(None);
    a_supervisor_that_has_ended(&away);
    let out = away.run(&["lease", "reconcile", "--device", &away.serial]);
    assert!(away.emulator_runs(), "{}", text(&out));
    assert!(away.says_smix_booted_it(), "{}", text(&out));
    let pid = format!("pid {}", away.pid());
    assert!(text(&out).contains(&pid), "{}", text(&out));
}

/// A cleanup ends the recorded process too, whether it was asked for an
/// owner's devices or for what nobody holds any more.
#[test]
fn a_cleanup_ends_the_recorded_process_adb_does_not_list() {
    let mut walked = 0;
    for (port, args) in [
        (6142, &["cleanup", "--owner", "made-up-task"][..]),
        (6144, &["cleanup", "--orphans"]),
    ] {
        let mut away = Away::new("cleaned", port, nothing_listed);
        away.booted_by_smix(Some(away.process()));
        let leases = smix_lease::store::LeaseDir::at(away.host.machine.join("leases"));
        let gone = super::host_state_is_read_back::a_process_that_has_ended();
        smix_lease::store::set_holder(&leases, &away.serial, gone).expect("an ended holder");
        let long_ago = "2026-01-01T00:00:00+00:00";
        smix_lease::owners::note(&leases, &away.serial, "booted", "made-up-task", long_ago)
            .expect("the owner is writable");
        let mut lease = smix_lease::store::read(&leases, &away.serial)
            .expect("read")
            .expect("a ledger");
        lease.heartbeat_at = long_ago.into();
        smix_lease::store::write(&leases, &lease).expect("the ledger is writable");
        let out = away.run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
        assert!(!away.emulator_runs(), "{args:?}: {}", text(&out));
        assert!(!away.says_smix_booted_it(), "{args:?}: {}", text(&out));
        walked += 1;
    }
    assert_eq!(walked, 2);
}

/// Nothing here waits: each only says whether the device is on.
#[test]
fn no_command_takes_an_emulator_that_runs_for_one_that_has_gone() {
    let mut away = Away::new("still-on", 6138, nothing_listed);
    away.booted_by_smix(None);
    let pruned = away.run(&["lease", "prune"]);
    assert!(away.says_smix_booted_it(), "{}", text(&pruned));
    assert!(!text(&pruned).contains("left without"), "{}", text(&pruned));

    let status = away.run(&["status", "--device", &away.serial, "--json"]);
    let said = object(&status, "smix status --json");
    assert_eq!(said["devices"][0]["running"], true, "{said}");

    let leases = smix_lease::store::LeaseDir::at(away.host.machine.join("leases"));
    let changes = vec![smix_lease::environment::EnvChange {
        setting: "appearance".into(),
        before: "light".into(),
        app: None,
    }];
    let changed = smix_lease::Resource::Environment { changes };
    smix_lease::store::add_resource(&leases, &away.serial, changed).expect("writable");
    let cleaned = away.run(&["cleanup", "--orphans", "--json"]);
    let said = object(&cleaned, "smix cleanup --json");
    assert_eq!(said["settingsLeft"][0]["reason"], "not-answering", "{said}");

    smix_lease::owners::created::record_created(&away.host.machine, &away.avd, "android")
        .expect("the record is writable");
    let deleted = away.run(&["sim", "delete", "--device", &away.alias]);
    assert_eq!(deleted.status.code(), Some(1), "{}", text(&deleted));
    assert!(text(&deleted).contains("running"), "{}", text(&deleted));
    assert!(away.emulator_runs());
}

/// The process is gone when it is asked about, or goes in the wait: that is
/// the state asked for, and is said with no process ended.
#[test]
fn an_emulator_whose_process_goes_in_the_wait_was_shut_down() {
    let mut away = Away::new("goes", 6140, leaves_adb_and_stays);
    away.booted_by_smix(None);
    let killed = away.host.at("killed");
    let pid = away.process();
    let quits = std::thread::spawn(move || {
        while !std::path::Path::new(&killed).exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_secs(2));
        let pid = libc::pid_t::try_from(pid.pid).expect("a pid");
        // SAFETY: a plain kill(2) of the stand-in this test started
        unsafe { libc::kill(pid, libc::SIGKILL) };
    });
    let out = shutdown(&away);
    quits.join().expect("the stand-in was told to quit");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(!away.emulator_runs());
    assert!(!away.says_smix_booted_it());
    let said = result(&out, "smix sim shutdown --json");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"], serde_json::Value::Null, "{said}");
}

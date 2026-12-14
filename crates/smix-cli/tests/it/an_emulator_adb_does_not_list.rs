//! An emulator whose process is alive while adb lists no device for it:
//! `sim boot` does not start a second one, and `sim shutdown` ends the
//! process only when this machine's ledger says smix started exactly it.
//!
//! A guest that restarts after a boot from a snapshot is in this state for
//! some seconds. `sim boot` used to start another emulator of the same
//! AVD, and `sim shutdown` exited 1 while the process kept the machine's
//! device budget.

use super::a_boot_is_said_last::boots_then;
use super::a_device_change_is_read_back::{Host, result};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::executable;
use smix_lease::store::{self, LeaseDir};
use smix_lease::{ProcIdentity, Resource};
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

/// A registered emulator alias whose AVD has a live process standing in
/// for its emulator, on a host whose `adb` is a stand-in.
pub(super) struct Away {
    pub(super) host: Host,
    pub(super) alias: String,
    pub(super) avd: String,
    pub(super) serial: String,
    pub(super) emulator: Child,
    others: Vec<Child>,
}

impl Drop for Away {
    fn drop(&mut self) {
        for child in std::iter::once(&mut self.emulator).chain(self.others.iter_mut()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// adb lists the serial once any of `markers` exists.
fn listed_once(serial: &str, markers: &[String]) -> String {
    let any = markers
        .iter()
        .map(|m| format!("[ -e '{m}' ]"))
        .collect::<Vec<_>>()
        .join(" || ");
    format!(
        "devices*) echo 'List of devices attached'; \
         if {any}; then echo '{serial}\tdevice'; fi; exit 0;;"
    )
}

impl Away {
    /// `arms` is given the host so it can name marker files in it.
    pub(super) fn new(tag: &str, port: u16, arms: impl FnOnce(&Host, &str) -> String) -> Self {
        let host = Host::new(tag);
        let alias = format!("away-{tag}");
        // smix finds the emulator of an AVD in the real process table, where
        // another run of these tests on the same machine has its stand-ins:
        // a name only this run uses, or smix waits for and names theirs
        let avd = format!("away-{tag}-{}-avd", std::process::id());
        let serial = format!("emulator-{port}");
        host.adb(&format!(
            "{}\n*emu\\ avd\\ name*) echo {avd}; echo OK; exit 0;;",
            arms(&host, &serial)
        ));
        let avds = host.dir.path().join("avd");
        std::fs::create_dir_all(&avds).expect("the temp dir is writable");
        std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
        let registered = host.run(&[
            "sim", "register", &alias, "--device", &serial, "--kind", "emulator", "--avd", &avd,
        ]);
        assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
        // read by the shell, never executed itself: its path is what makes
        // the command line an emulator's
        let stand_in = host.dir.path().join("qemu-system-stand-in");
        std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("the temp dir is writable");
        let emulator = Command::new("/bin/sh")
            .arg(&stand_in)
            .args(["-avd", &avd, "-port", &port.to_string()])
            .spawn()
            .expect("sh runs");
        Self {
            host,
            alias,
            avd,
            serial,
            emulator,
            others: Vec::new(),
        }
    }

    fn leases(&self) -> LeaseDir {
        LeaseDir::at(self.host.machine.join("leases"))
    }

    pub(super) fn pid(&self) -> u32 {
        self.emulator.id()
    }

    fn process(&self) -> ProcIdentity {
        smix_lease::holder::identify_checked(self.pid())
            .expect("the process table answers")
            .expect("the stand-in is running")
    }

    /// The ledger `sim boot` leaves once its own process has exited.
    fn booted_by_smix(&self, started: Option<ProcIdentity>) {
        let dir = self.leases();
        store::record_boot(&dir, &self.serial, true).expect("the ledger is writable");
        store::add_resource(
            &dir,
            &self.serial,
            Resource::Emulator {
                avd: self.avd.clone(),
                console_log: None,
                proc: started,
            },
        )
        .expect("the ledger is writable");
        let mut lease = store::read(&dir, &self.serial)
            .expect("read")
            .expect("a ledger");
        lease.holder.started_at = "previous holder of this pid".into();
        store::write(&dir, &lease).expect("the ledger is writable");
    }

    fn says_smix_booted_it(&self) -> bool {
        store::read(&self.leases(), &self.serial)
            .expect("read")
            .is_some_and(|lease| {
                lease
                    .known_resources()
                    .any(|r| matches!(r, Resource::Booted { by_us: true }))
            })
    }

    pub(super) fn emulator_runs(&mut self) -> bool {
        self.emulator
            .try_wait()
            .expect("the child is ours")
            .is_none()
    }

    fn emulator_exits_within(&mut self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if !self.emulator_runs() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// `smix` with these arguments, its adb client finding no server to
    /// ask: every look at adb goes to the stand-in.
    pub(super) fn run(&self, args: &[&str]) -> Output {
        let nobody = super::nobody_listens::nobody_listens();
        self.host
            .command(args)
            .env("ANDROID_ADB_SERVER_PORT", &nobody)
            .output()
            .expect("smix runs")
    }

    fn shutdown(&self) -> Output {
        self.run(&["sim", "shutdown", "--device", &self.alias, "--json"])
    }

    /// The refusal: exit 1, one object, and the process still running.
    fn refused(&mut self, out: &Output) -> String {
        assert_eq!(out.status.code(), Some(1), "{}", text(out));
        let said = object(out, "smix sim shutdown --json");
        assert_eq!(said["ok"], false, "{said}");
        // a ledger, a holder or a process table of this machine's
        assert_eq!(said["cause"], "host", "{said}");
        assert!(
            self.emulator_runs(),
            "the process was ended by a shutdown that refused: {}",
            text(out)
        );
        let why = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(
            why.contains(&format!("pid {}", self.pid())) && why.contains(&self.avd),
            "the refusal does not name the AVD and the process: {why}"
        );
        why
    }
}

fn nothing_listed(_: &Host, _: &str) -> String {
    "devices*) echo 'List of devices attached'; exit 0;;".to_string()
}

#[test]
fn a_shutdown_ends_the_process_smix_started_and_says_how() {
    let mut away = Away::new("ended", 5902, nothing_listed);
    away.booted_by_smix(Some(away.process()));
    let pid = away.pid();
    let out = away.shutdown();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        !away.says_smix_booted_it(),
        "the boot record outlived the emulator"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("waiting up to 30s")
            && stderr.contains(&away.avd)
            && stderr.contains(&format!("pid {pid}")),
        "the wait was not said with the AVD, the process and its limit: {stderr}"
    );
    assert!(
        away.emulator_exits_within(Duration::from_secs(5)),
        "the process is still running after a shutdown that exited 0: {}",
        text(&out)
    );
    let said = result(&out, "smix sim shutdown --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "endedBy": "process", "pid": pid, "snapshotSaved": false }),
        "{said}"
    );
}

#[test]
fn a_shutdown_without_a_record_of_the_process_ends_nothing() {
    let mut cases = 0;
    for (tag, port, recorded) in [("no-ledger", 5904, false), ("no-process", 5906, true)] {
        let mut away = Away::new(tag, port, nothing_listed);
        if recorded {
            // the ledger a smix that kept no process identity wrote
            away.booted_by_smix(None);
        }
        let out = away.shutdown();
        let why = away.refused(&out);
        assert!(
            why.contains("no record that smix started this process"),
            "{tag}: {why}"
        );
        assert_eq!(away.says_smix_booted_it(), recorded, "{tag}");
        cases += 1;
    }
    assert_eq!(cases, 2);
}

/// The identity of `child` once its command line reads `cmd`. Linux hands
/// the parent back while the child still shows the parent's command line,
/// and an identity read then names this test binary as the holder.
fn identity_once_it_reads(child: &Child, cmd: &str) -> ProcIdentity {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let read = smix_lease::holder::identify_checked(child.id())
            .expect("the process table answers")
            .expect("the child is running");
        if read.cmd == cmd {
            return read;
        }
        assert!(
            Instant::now() < until,
            "the child never showed its command line: {read:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_shutdown_is_refused_while_another_live_process_holds_the_emulator() {
    let mut away = Away::new("held", 5908, nothing_listed);
    away.booted_by_smix(Some(away.process()));
    let holder = Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("sleep runs");
    let held_by = identity_once_it_reads(&holder, "sleep 300");
    away.others.push(holder);
    store::set_holder(&away.leases(), &away.serial, held_by.clone()).expect("writable");
    let out = away.shutdown();
    let why = away.refused(&out);
    // the whole sentence: a note about the ledger names the holder too
    assert!(
        why.contains(&format!(
            "{} is held by pid {} (`sleep 300`), which is still alive, so nothing was ended",
            away.serial, held_by.pid
        )),
        "the refusal does not name the holder: {why}"
    );
    assert!(away.says_smix_booted_it());
}

#[test]
fn a_shutdown_ends_nothing_when_the_pid_is_another_process_than_the_one_recorded() {
    let mut away = Away::new("reused", 5910, nothing_listed);
    let mut recorded = away.process();
    recorded.started_at = "Thu Jan  1 00:00:00 2026".into();
    away.booted_by_smix(Some(recorded));
    let out = away.shutdown();
    let why = away.refused(&out);
    assert!(
        why.contains("is not the process smix recorded starting"),
        "{why}"
    );
    assert!(away.says_smix_booted_it());
}

/// Write `marker` after `after`, as a guest that came back to adb.
fn comes_back(marker: String, after: Duration) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(after);
        std::fs::write(marker, "").expect("the temp dir is writable");
    })
}

#[test]
fn a_shutdown_whose_emulator_comes_back_to_adb_is_the_ordinary_one() {
    let mut away = Away::new("returned", 5912, |host, serial| {
        format!(
            "devices*) echo 'List of devices attached'; \
             if [ -e '{back}' ] && [ ! -e '{killed}' ]; then echo '{serial}\tdevice'; fi; exit 0;;\n\
             *emu\\ kill*) touch '{killed}'; exit 0;;",
            back = host.at("back"),
            killed = host.at("killed"),
        )
    });
    away.booted_by_smix(Some(away.process()));
    let back = comes_back(away.host.at("back"), Duration::from_secs(3));
    let out = away.shutdown();
    back.join().expect("the marker was written");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let asked = away.host.asked();
    assert!(
        asked.contains(&format!("-s {} emu kill", away.serial)),
        "the emulator answered adb again and was not stopped through it: {asked:?}"
    );
    assert!(
        away.emulator_runs(),
        "an emulator that answered adb again was ended by its pid"
    );
    let said = result(&out, "smix sim shutdown --json");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"], serde_json::Value::Null, "{said}");
}

/// The stand-in launcher: a second emulator started leaves `started`.
pub(super) fn launcher(host: &Host) {
    let dir = host.dir.path().join("sdk").join("emulator");
    std::fs::create_dir_all(&dir).expect("the temp dir is writable");
    executable(
        &dir.join("emulator"),
        &format!("#!/bin/sh\ntouch '{}'\nexit 0\n", host.at("started")),
    );
}

#[test]
fn a_boot_does_not_start_a_second_emulator_and_fails_naming_the_process() {
    let mut away = Away::new("second", 5914, |host, serial| {
        format!(
            "{}\n{}",
            listed_once(serial, &[host.at("started")]),
            boots_then(&host.at("gone"), ":")
        )
    });
    launcher(&away.host);
    let out = away.run(&["sim", "boot", "--device", &away.alias, "--json"]);
    assert!(
        !std::path::Path::new(&away.host.at("started")).exists(),
        "a second emulator was started for an AVD whose emulator process is alive: {}",
        text(&out)
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("waiting up to 30s") && stderr.contains(&format!("pid {}", away.pid())),
        "the wait was not said: {stderr}"
    );
    let said = object(&out, "smix sim boot --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verb"], "sim boot", "{said}");
    // the emulator is here and does not answer adb
    assert_eq!(said["cause"], "device", "{said}");
    let why = &stderr;
    assert!(
        why.contains(&away.avd)
            && why.contains(&format!("pid {}", away.pid()))
            && why.contains("adb lists no device for it")
            && why.contains("did not start a second emulator"),
        "{why}"
    );
    assert!(away.emulator_runs());
}

#[test]
fn a_boot_whose_emulator_comes_back_to_adb_reads_it_as_already_running() {
    let mut away = Away::new("back", 5916, |host, serial| {
        format!(
            "{}\n{}",
            listed_once(serial, &[host.at("back"), host.at("started")]),
            boots_then(&host.at("gone"), ":")
        )
    });
    launcher(&away.host);
    let back = comes_back(away.host.at("back"), Duration::from_secs(3));
    let out = away.run(&["sim", "boot", "--device", &away.alias, "--json"]);
    back.join().expect("the marker was written");
    assert!(
        !std::path::Path::new(&away.host.at("started")).exists(),
        "a second emulator was started for an AVD whose emulator process is alive: {}",
        text(&out)
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"]["bootId"], "id-a", "{said}");
    assert!(away.emulator_runs());
}

//! An emulator whose process is alive while adb lists no device for it:
//! `sim boot` does not start a second one, and `sim shutdown` ends the
//! process only when this machine's ledger says smix started exactly it.
//!
//! After `sim boot` has returned, adb can stop listing an emulator's serial
//! for some seconds while its process stays; one such gap was read as a
//! kernel restart (a new boot id), and what started it was not read.
//! `sim boot` used to start another emulator of the same AVD, and `sim
//! shutdown` exited 1 while the process kept the machine's device budget.
//!
//! Each run here that stays away waits the real 30 s. The wait itself is
//! read on tokio's paused clock, and the refusals of a shutdown (no
//! record, another holder, another process on the pid) against a ledger,
//! in the binary's own tests; the one with no ledger is also said whole by
//! a run in `an_emulator_adb_does_not_list_is_said_whole`.

use super::a_boot_is_said_last::boots_then;
use super::a_device_change_is_read_back::{Host, result};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::executable;
use smix_lease::store::{self, LeaseDir};
use smix_lease::{ProcIdentity, Resource};
use std::os::unix::process::CommandExt;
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
}

impl Drop for Away {
    fn drop(&mut self) {
        let _ = self.emulator.kill();
        let _ = self.emulator.wait();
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
        // read by the shell, never executed itself: the shell under its name
        // is what makes the process an emulator's
        let stand_in = host.dir.path().join("qemu-system-stand-in");
        std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("the temp dir is writable");
        let emulator = Command::new("/bin/sh")
            .arg0(&stand_in)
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
        }
    }

    fn leases(&self) -> LeaseDir {
        LeaseDir::at(self.host.machine.join("leases"))
    }

    pub(super) fn pid(&self) -> u32 {
        self.emulator.id()
    }

    pub(super) fn process(&self) -> ProcIdentity {
        smix_lease::holder::identify_checked(self.pid())
            .expect("the process table answers")
            .expect("the stand-in is running")
    }

    /// The ledger `sim boot` leaves once its own process has exited.
    pub(super) fn booted_by_smix(&self, started: Option<ProcIdentity>) {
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

    pub(super) fn says_smix_booted_it(&self) -> bool {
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
}

pub(super) fn nothing_listed(_: &Host, _: &str) -> String {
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
             *emu\\ kill*) touch '{killed}'; kill \"$(cat '{pid}')\"; exit 0;;",
            back = host.at("back"),
            killed = host.at("killed"),
            pid = host.at("pid"),
        )
    });
    away.booted_by_smix(Some(away.process()));
    std::fs::write(away.host.at("pid"), away.pid().to_string()).expect("writable");
    let back = comes_back(away.host.at("back"), Duration::from_secs(3));
    let out = away.shutdown();
    back.join().expect("the marker was written");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let asked = away.host.asked();
    assert!(
        asked.contains(&format!("-s {} emu kill", away.serial)),
        "the emulator answered adb again and was not stopped through it: {asked:?}"
    );
    assert!(!away.emulator_runs(), "it quit when it was told to");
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

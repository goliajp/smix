//! One emulator the process table shows in two rows is one device to the
//! device budget.
//!
//! A process that forks keeps its command line in the child until the
//! child runs another program, so for that long the table holds two rows
//! naming one AVD and one port. A budget that reads each row as a device
//! names the serial twice among those it left out, and holds its memory
//! twice among those it counted.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// A stand-in emulator in two rows: the shell reading the script, and the
/// child it forked, which runs no other program and so keeps the shell's
/// command line.
struct Twice {
    shell: Child,
    gate: PathBuf,
    avd: String,
    serial: String,
}

/// Every row of the process table that reads as an emulator of `avd`,
/// each row on its own.
fn rows_of(avd: &str) -> Vec<smix_adb::EmulatorProcess> {
    smix_lease::procinfo::list()
        .iter()
        .filter(|r| r.cmd.contains(avd))
        .filter_map(|r| {
            let args = smix_lease::procinfo::args(r.pid).ok().flatten()?;
            smix_adb::emulator_process(r.pid, &args)
        })
        .filter(|p| p.avd == avd)
        .collect()
}

impl Twice {
    fn start(host: &Host, avd: &str, port: u32) -> Self {
        // read by the shell, never executed itself: the shell under its name
        // is what makes the process an emulator's
        let stand_in = host.dir.path().join(format!("qemu-system-twice-{port}"));
        // the child waits at the gate, a builtin all the way: nothing forks again
        std::fs::write(&stand_in, "( read _ < \"$0.gate\" ) &\nwait\n")
            .expect("the temp dir is writable");
        let gate_at = format!("{}.gate", stand_in.display());
        let made = Command::new("mkfifo")
            .arg(&gate_at)
            .status()
            .expect("mkfifo runs");
        assert!(made.success(), "mkfifo {gate_at}");
        let shell = Command::new("/bin/sh")
            .arg0(&stand_in)
            .arg(&stand_in)
            .args(["-avd", avd, "-port", &port.to_string()])
            .spawn()
            .expect("sh runs");
        let twice = Twice {
            shell,
            gate: PathBuf::from(gate_at),
            avd: avd.to_string(),
            serial: format!("emulator-{port}"),
        };
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let rows = rows_of(avd);
            if rows.len() == 2 {
                assert_ne!(rows[0].pid, rows[1].pid, "{rows:?}");
                assert!(
                    rows.iter()
                        .all(|r| r.serial().as_deref() == Some(twice.serial.as_str())),
                    "{rows:?}"
                );
                return twice;
            }
            assert!(
                Instant::now() < until,
                "the process table shows {} rows for the stand-in, not 2",
                rows.len()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Twice {
    fn drop(&mut self) {
        let _ = self.shell.kill();
        let _ = self.shell.wait();
        // held open until the child has read its line and gone
        let gate = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.gate);
        if let Ok(mut gate) = gate {
            let _ = gate.write_all(b"\n");
            let until = Instant::now() + Duration::from_secs(10);
            while !rows_of(&self.avd).is_empty() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn port(nth: u32) -> u32 {
    20_000 + (std::process::id() % 1000) * 10 + nth
}

/// No simulators here, so the room held is the emulators' alone.
fn no_simulators(host: &Host) {
    host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}';;");
}

#[test]
fn an_emulator_left_out_is_named_once() {
    let host = Host::new("two-rows-left-out");
    let avd = format!("two-rows-left-out-{}-avd", std::process::id());
    let twice = Twice::start(&host, &avd, port(0));

    let out = host.run(&["sim", "budget", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim budget --json");
    let named: Vec<&serde_json::Value> = said["notCounted"]
        .as_array()
        .expect("notCounted is a list")
        .iter()
        .filter(|e| e["avd"] == avd.as_str())
        .collect();
    assert_eq!(
        named,
        [&serde_json::json!({ "serial": twice.serial, "avd": avd })],
        "one emulator in two rows of the process table is left out once: {said}"
    );

    let out = host.run(&["sim", "budget"]);
    let printed = String::from_utf8_lossy(&out.stdout);
    let times = printed
        .matches(&format!("{} ({avd})", twice.serial))
        .count();
    assert_eq!(times, 1, "{printed}");
}

#[test]
fn an_emulator_counted_holds_its_memory_once() {
    let host = Host::new("two-rows-counted");
    no_simulators(&host);
    let avd = format!("two-rows-counted-{}-avd", std::process::id());
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let twice = Twice::start(&host, &avd, port(1));

    let out = host.run(&["sim", "budget", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim budget --json");
    // an AVD with no config.ini is weighed as an Android tablet, 8 GiB
    assert_eq!(
        said["room"],
        serde_json::json!({ "budgetGib": 64, "usedGib": 8, "freeGib": 56 }),
        "one emulator in two rows of the process table holds its memory once: {said}"
    );

    let out = host.run(&["sim", "budget"]);
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(
        printed.contains("8 held by 1 running, 56 free"),
        "{printed}"
    );
    assert_eq!(
        printed
            .matches(&format!("  {} (Android tablet", twice.serial))
            .count(),
        1,
        "{printed}"
    );
}

#[test]
fn a_second_tablet_fits_beside_one_emulator_in_two_rows() {
    let host = Host::new("two-rows-fits");
    no_simulators(&host);
    let avd = format!("two-rows-fits-{}-avd", std::process::id());
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let _twice = Twice::start(&host, &avd, port(2));

    // one tablet running and one asked for: 16 GiB, all of this budget
    let out = host
        .command(&["sim", "budget", "--need", "android-tablet", "--json"])
        .env("SMIX_DEVICE_BUDGET_GIB", "16")
        .output()
        .expect("smix runs");
    let said = object(&out, "sim budget --need --json");
    assert_eq!(
        (out.status.code(), &said["short"]),
        (Some(0), &serde_json::json!([])),
        "a tablet that fits was refused for a running one counted twice: {}",
        text(&out)
    );
}

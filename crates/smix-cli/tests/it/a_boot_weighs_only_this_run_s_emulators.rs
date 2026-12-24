//! `sim boot` in a test weighs the emulators of the AVD home the test
//! made, not every emulator process on the machine.
//!
//! The device budget counts emulator processes from the real process table.
//! Other tests running beside this one start stand-in emulators of their
//! own, and each one counted as an Android tablet, so a budget the size of a
//! real machine's refused boots that had room.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Eight Android tablets fill the 64 GiB budget the test host is given.
pub(super) const OTHERS: u16 = 8;

/// Stand-in emulators of another run of the tests, ended when dropped.
pub(super) struct Others(Vec<Child>);

impl Drop for Others {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Start `OTHERS` stand-in emulators whose AVDs are not in `host`'s AVD
/// home, and wait until the process table shows each one's command line.
pub(super) fn another_run_s_emulators(host: &Host, prefix: &str) -> Others {
    let base = 30_000 + u16::try_from(std::process::id() % 1000).expect("under 1000") * 10;
    let wanted: Vec<_> = (0..OTHERS)
        .map(|i| (format!("{prefix}-{i}"), base + i))
        .collect();
    emulators_in_the_process_table(host, &wanted)
}

/// Start a stand-in emulator for each AVD and port, and wait until the
/// process table shows each one's command line.
pub(super) fn emulators_in_the_process_table(host: &Host, wanted: &[(String, u16)]) -> Others {
    let wanted: Vec<_> = wanted
        .iter()
        .map(|(avd, port)| (avd.clone(), Some(*port)))
        .collect();
    stand_ins(host, &wanted)
}

/// As a person starts one: its command line names the AVD and no port.
fn an_emulator_without_a_port(host: &Host, avd: &str) -> Others {
    stand_ins(host, &[(avd.to_string(), None)])
}

fn stand_ins(host: &Host, wanted: &[(String, Option<u16>)]) -> Others {
    // read by the shell, never executed itself: the shell under its name is
    // what makes the process an emulator's
    let stand_in = host.dir.path().join("qemu-system-stand-in");
    std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("the temp dir is writable");
    let others = Others(
        wanted
            .iter()
            .map(|(avd, port)| {
                let mut emulator = Command::new("/bin/sh");
                emulator.arg0(&stand_in).arg(&stand_in).args(["-avd", avd]);
                if let Some(port) = port {
                    emulator.arg("-port").arg(port.to_string());
                }
                emulator.spawn().expect("sh runs")
            })
            .collect(),
    );
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let seen = smix_adb::emulator_processes()
            .iter()
            .filter(|p| {
                let port = p.port.as_ref().and_then(|port| port.parse().ok());
                wanted.contains(&(p.avd.clone(), port))
            })
            .count();
        if seen == wanted.len() {
            return others;
        }
        assert!(
            Instant::now() < until,
            "the process table shows {seen} of the {} stand-in emulators",
            wanted.len()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_boot_is_not_refused_for_another_run_s_emulators() {
    let host = Host::new("weighed");
    let prefix = format!("another-run-{}-avd", std::process::id());
    let _others = another_run_s_emulators(&host, &prefix);
    host.adb("devices*) echo 'List of devices attached'; exit 0;;");
    // a directory where the emulator program goes: the start is tried and
    // fails at once, where a program that ran would be waited for
    let emulator = host
        .dir
        .path()
        .join("sdk")
        .join("emulator")
        .join("emulator");
    std::fs::create_dir_all(&emulator).expect("the temp dir is writable");
    let avd = format!("weighed-{}-avd", std::process::id());
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let registered = host.run(&[
        "sim",
        "register",
        "weighed",
        "--device",
        "emulator-5996",
        "--kind",
        "emulator",
        "--avd",
        &avd,
    ]);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));

    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&["sim", "boot", "--device", "weighed"])
        .env("ANDROID_ADB_SERVER_PORT", &nobody)
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert!(
        said.contains("spawn adb failed") && !said.contains("not booting"),
        "the emulator was never started, so the boot was weighed against another run's \
         emulators: {said}"
    );
}

/// An emulator holds its memory however it was started. The one whose AVD
/// this home holds is weighed, the other is said to be left out.
#[test]
fn an_emulator_started_without_a_port_is_weighed() {
    let host = Host::new("no-port");
    let (ours, theirs) = (
        format!("no-port-{}-ours", std::process::id()),
        format!("no-port-{}-theirs", std::process::id()),
    );
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{ours}.ini")), "").expect("the temp dir is writable");
    let _ours = an_emulator_without_a_port(&host, &ours);
    let _theirs = an_emulator_without_a_port(&host, &theirs);

    let out = host.run(&["sim", "budget"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let printed = String::from_utf8_lossy(&out.stdout);
    let id = format!("avd:{ours}");
    let lines: Vec<&str> = printed.lines().filter(|l| l.contains(&id)).collect();
    assert_eq!(lines.len(), 1, "{} lines name {id}: {printed}", lines.len());
    let line = lines[0];
    assert!(line.contains("no serial"), "{line}");
    assert!(!line.contains("unreadable"), "{line}");
    assert!(
        line.contains("about ") && !line.contains("about 0 GiB"),
        "{line}"
    );

    let left_out: Vec<&str> = printed.lines().filter(|l| l.contains(&theirs)).collect();
    assert_eq!(left_out.len(), 1, "{printed}");
    assert!(
        left_out[0].starts_with("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1: "),
        "{}",
        left_out[0]
    );
    assert!(!left_out[0].contains(&ours), "{}", left_out[0]);
}

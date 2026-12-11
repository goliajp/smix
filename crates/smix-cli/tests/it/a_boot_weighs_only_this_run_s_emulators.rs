//! `sim boot` in a test weighs the emulators of the AVD home the test
//! made, not every emulator process on the machine.
//!
//! The device budget counts emulator processes from the real process table.
//! Other tests running beside this one start stand-in emulators of their
//! own, and each one counted as an Android tablet, so a budget the size of a
//! real machine's refused boots that had room.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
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
    // read by the shell, never executed itself: its path is what makes the
    // command line an emulator's
    let stand_in = host.dir.path().join("qemu-system-stand-in");
    std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("the temp dir is writable");
    let base = 30_000 + u16::try_from(std::process::id() % 1000).expect("under 1000") * 10;
    let others = Others(
        (0..OTHERS)
            .map(|i| {
                Command::new("/bin/sh")
                    .arg(&stand_in)
                    .args(["-avd", &format!("{prefix}-{i}"), "-port"])
                    .arg((base + i).to_string())
                    .spawn()
                    .expect("sh runs")
            })
            .collect(),
    );
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let seen = smix_adb::emulator_processes()
            .iter()
            .filter(|p| p.avd.starts_with(prefix) && p.serial().is_some())
            .count();
        if seen == usize::from(OTHERS) {
            return others;
        }
        assert!(
            Instant::now() < until,
            "the process table shows {seen} of the {OTHERS} stand-in emulators"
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

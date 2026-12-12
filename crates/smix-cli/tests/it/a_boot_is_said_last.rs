//! `smix sim boot` says a device is booted last, after everything smix
//! does to it once it is up and after one more read of it.
//!
//! `booted:` used to be printed as soon as an emulator had answered for
//! ten seconds, ahead of smix's own adb calls: an emulator that left adb
//! in between was reported as booted by a command that then failed, or by
//! one that exited 0 a second before the next command found no device.

use super::a_boot_is_held_before_smix_s_own_calls::{
    assert_held, readings_before_own_call, stamp_first_booted, stamp_first_own_call,
};
use super::a_device_change_is_read_back::{Host, OFFLINE, listed, result};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{LIST_FAILS, SIMULATOR, simulator};
use super::every_command_answers_in_json::{EMULATOR, executable};

/// The arms of an emulator that says it is booted, from kernel `id-a`,
/// until smix has made a call of its own after the boot (a `dumpsys` or a
/// settings read); from then on a boot reading is answered by `later`. The
/// first booted reading and smix's first own call are stamped.
pub(super) fn boots_then(host_gone: &str, later: &str) -> String {
    format!(
        "*boot_id*) if [ -e '{host_gone}' ]; then {later}; fi; {booted} echo 1; echo id-a; exit 0;;\n\
         *dumpsys*|*settings\\ list*) {own} touch '{host_gone}'; exit 0;;\n\
         *emu\\ network\\ status*) echo 'download speed: 0 bits/s'; \
         echo 'upload speed: 0 bits/s'; echo 'minimum latency: 0 ms'; \
         echo 'maximum latency: 0 ms'; echo OK; exit 0;;",
        booted = stamp_first_booted(host_gone),
        own = stamp_first_own_call(host_gone),
    )
}

/// The arm of an emulator found running whose console names its AVD.
pub(super) const NAMES_ITS_AVD: &str = "*emu\\ avd\\ name*) echo found-avd; echo OK; exit 0;;";

fn boot_readings(asked: &[String]) -> Vec<usize> {
    asked
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("boot_id"))
        .map(|(at, _)| at)
        .collect()
}

/// An emulator that answers as booted and is offline when smix reads it
/// once more after its own calls: the boot is not said.
#[test]
fn a_boot_is_not_said_when_the_emulator_is_gone_after_smix_s_own_calls() {
    let mut read = 0;
    for json in [false, true] {
        let host = Host::new("boot-gone");
        host.adb(&format!(
            "{}\n{}",
            listed(),
            boots_then(&host.at("gone"), OFFLINE)
        ));
        let mut args = vec!["sim", "boot", "--device", EMULATOR];
        if json {
            args.push("--json");
        }
        let out = host.run(&args);
        let asked = host.asked();
        assert_eq!(
            out.status.code(),
            Some(1),
            "the emulator was offline at the last read and `smix {}` did not exit 1: {}\n\
             adb was asked:\n{}",
            args.join(" "),
            text(&out),
            asked.join("\n")
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.lines().any(|l| l.starts_with("booted:")),
            "`booted:` was printed for an emulator that had left adb: {stdout}"
        );
        let readings = boot_readings(&asked);
        let own_call = asked
            .iter()
            .rposition(|l| l.contains("dumpsys") || l.contains("settings list"))
            .expect("smix made no call of its own after the boot");
        assert_eq!(readings.len(), 2, "boot readings: {asked:?}");
        assert!(
            readings[0] < own_call && own_call < readings[1],
            "the last reading was not made after smix's own calls: {asked:?}"
        );
        if json {
            let said = result(&out, "smix sim boot --json");
            assert_eq!(said["ok"], false, "{said}");
            assert_eq!(said["verb"], "sim boot", "{said}");
            assert_eq!(said["verified"], false, "{said}");
            assert_eq!(
                said["device"],
                serde_json::json!({ "id": EMULATOR, "kind": "emulator" }),
                "{said}"
            );
            let why = said["why"].as_str().expect("a reason");
            assert!(
                why.contains("device offline"),
                "the reason does not say what the last read answered: {why}"
            );
        }
        read += 1;
    }
    assert_eq!(read, 2);
}

/// The same through the wait: the emulator is off, smix starts it, it
/// answers `sys.boot_completed=1` from one kernel for the whole wait, and
/// is offline at the read after smix's own calls.
///
/// This test takes as long as the wait itself asks an emulator to hold
/// (ten seconds): the wait has no shorter setting, and one added for a
/// test would be a way to hand on a device sooner than the wait allows.
#[test]
fn a_boot_waited_for_is_not_said_when_the_emulator_is_gone_after_it() {
    let host = Host::new("boot-waited");
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; exit 0;;\n{}",
        boots_then(&host.at("gone"), OFFLINE)
    ));
    let emulator = host.dir.path().join("sdk").join("emulator");
    std::fs::create_dir_all(&emulator).expect("the temp dir is writable");
    executable(&emulator.join("emulator"), "#!/bin/sh\nexit 0\n");
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join("made-up-avd.ini"), "").expect("the temp dir is writable");
    let registered = host.run(&[
        "sim",
        "register",
        "made-up",
        "--device",
        EMULATOR,
        "--kind",
        "emulator",
        "--avd",
        "made-up-avd",
    ]);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));

    let out = host.run(&["sim", "boot", "--device", "made-up", "--json"]);
    let asked = host.asked();
    assert_eq!(
        out.status.code(),
        Some(1),
        "the emulator was offline at the last read and `sim boot` did not exit 1: {}\n\
         adb was asked:\n{}",
        text(&out),
        asked.join("\n")
    );
    assert_held(&host.at("gone"), readings_before_own_call(&asked), &asked);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("booted:"),
        "`booted:` was printed for an emulator that had left adb: {stdout}"
    );
    // the stand-in emulator exits at once, so its process is not recorded
    let said = object(&out, "smix sim boot --json");
    assert!(said["processNotRecorded"].is_string(), "{said}");
    assert_eq!(said["ok"], false, "{said}");
    // a failed result carries its cause, whichever it is
    assert!(said["cause"].is_string(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert!(
        said["why"]
            .as_str()
            .is_some_and(|why| why.contains("device offline")),
        "{said}"
    );
}

/// The emulator answers from the same kernel after smix's own calls: the
/// boot is said, after everything smix did, and is verified. From another
/// kernel it is not said.
#[test]
fn a_boot_is_said_after_smix_s_own_calls_when_the_same_kernel_answers() {
    let host = Host::new("boot-held");
    host.adb(&format!(
        "{NAMES_ITS_AVD}\n{}\n{}",
        listed(),
        boots_then(&host.at("gone"), ":")
    ));
    let out = host.run(&["sim", "boot", "--device", EMULATOR]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = stdout.lines().collect();
    let booted = lines
        .iter()
        .position(|l| *l == format!("booted: {EMULATOR}"))
        .unwrap_or_else(|| panic!("no `booted: {EMULATOR}` line: {stdout}"));
    let settings = lines
        .iter()
        .position(|l| l.starts_with("settings:"))
        .unwrap_or_else(|| panic!("no `settings:` line: {stdout}"));
    assert!(
        settings < booted,
        "`booted:` was printed before smix's own calls were done: {stdout}"
    );
    assert_eq!(
        booted,
        lines.len() - 1,
        "`booted:` is the last line: {stdout}"
    );

    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "bootId": "id-a" }),
        "{said}"
    );

    let other = Host::new("boot-restarted");
    other.adb(&format!(
        "{}\n{}",
        listed(),
        boots_then(&other.at("gone"), "echo 1; echo id-b; exit 0")
    ));
    let out = other.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("id-a") && why.contains("id-b"),
        "the reason does not name both kernels: {why}"
    );
}

/// An emulator another session started seconds ago: adb lists it and it
/// has not finished booting. smix waits for it, as it does for one it
/// started, before any call of its own.
///
/// This test takes as long as the wait asks an emulator to hold.
#[test]
fn an_emulator_listed_and_still_booting_is_waited_for_before_smix_s_own_calls() {
    let host = Host::new("boot-still-coming");
    let count = host.at("readings");
    let gone = host.at("gone");
    // the readings advance on smix's calls: unbooted for its first three
    host.adb(&format!(
        "{NAMES_ITS_AVD}\n{}\n\
         *boot_id*) echo x >> '{count}'; \
         if [ \"$(wc -l < '{count}')\" -le 3 ]; then echo 0; else {booted} echo 1; fi; \
         echo id-a; exit 0;;\n{}",
        listed(),
        boots_then(&gone, ":"),
        booted = stamp_first_booted(&gone),
    ));
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    let asked = host.asked();
    assert_eq!(
        out.status.code(),
        Some(0),
        "the emulator finished booting three readings in and `sim boot` did not exit 0: {}\n\
         adb was asked:\n{}",
        text(&out),
        asked.join("\n")
    );
    let booted = readings_before_own_call(&asked).saturating_sub(3);
    assert_held(&gone, booted, &asked);
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "bootId": "id-a" }),
        "{said}"
    );
}

/// A boot that is not said because one of smix's own calls failed says
/// that, and that the device is still running: it never says "booted".
#[test]
fn a_boot_stopped_by_smix_s_own_calls_says_why_and_that_the_device_still_runs() {
    let pattern_lock = "*dumpsys\\ user*) echo '  Started users state: [0=RUNNING_LOCKED]'; exit 0;;\n\
         *dumpsys\\ window*) echo '  isKeyguardShowing=true'; exit 0;;\n\
         *dumpsys\\ lock_settings*) echo 'CredentialType: PATTERN'; exit 0;;";
    let settings_unread = format!("*settings\\ list*) {OFFLINE};;");
    let cases = [
        (pattern_lock, "locked by a pattern"),
        (settings_unread.as_str(), "device offline"),
    ];
    let mut read = 0;
    for (arms, part) in cases {
        let host = Host::new("boot-own-call");
        host.adb(&format!(
            "{}\n{arms}\n{}",
            listed(),
            boots_then(&host.at("gone"), ":")
        ));
        let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let said = result(&out, "smix sim boot --json");
        assert_eq!(said["ok"], false, "{said}");
        assert_eq!(said["verified"], false, "{said}");
        let why = said["why"].as_str().expect("a reason");
        assert!(
            why.contains(part),
            "the reason does not say `{part}`: {why}"
        );
        assert!(
            why.contains("is not reported as booted because"),
            "the reason does not say the boot is not reported, and why: {why}"
        );
        assert!(
            why.contains("still running"),
            "the reason does not say the device is still running: {why}"
        );
        assert!(
            !why.contains("booted, but"),
            "the reason says booted of a boot that is not reported: {why}"
        );
        read += 1;
    }
    assert_eq!(read, 2);
}

/// A simulator: `booted:` is the last line, after the settings smix reads
/// or applies; and when one of those calls fails the boot is not said and
/// the result carries why.
#[test]
fn a_simulator_s_boot_is_said_after_smix_s_own_calls_or_not_at_all() {
    let host = Host::new("sim-boot");
    host.xcrun(&simulator(&host));
    let out = host.run(&["sim", "boot", "--device", SIMULATOR]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nxcrun was asked:\n{}",
        text(&out),
        host.asked_xcrun().join("\n")
    );
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = stdout.lines().collect();
    let booted = lines
        .iter()
        .position(|l| *l == format!("booted: {SIMULATOR}"))
        .unwrap_or_else(|| panic!("no `booted: {SIMULATOR}` line: {stdout}"));
    let settings = lines
        .iter()
        .position(|l| l.starts_with("settings:"))
        .unwrap_or_else(|| panic!("no `settings:` line: {stdout}"));
    assert!(
        settings < booted,
        "`booted:` was printed before smix's own calls were done: {stdout}"
    );
    assert_eq!(
        booted,
        lines.len() - 1,
        "`booted:` is the last line: {stdout}"
    );
    let out = host.run(&["sim", "boot", "--device", SIMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["device"],
        serde_json::json!({ "id": SIMULATOR, "kind": "simulator" }),
        "{said}"
    );

    let mut read = 0;
    for json in [false, true] {
        let host = Host::new("sim-boot-own-call");
        // the list stops answering once the simulator is up
        host.xcrun(&format!(
            "simctl\\ bootstatus*) touch '{}' '{}'; exit 0;;\n{}",
            host.at("on"),
            host.at("list-fails"),
            simulator(&host)
        ));
        let mut args = vec!["sim", "boot", "--device", SIMULATOR];
        if json {
            args.push("--json");
        }
        let out = host.run(&args);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.lines().any(|l| l.starts_with("booted:")),
            "`booted:` was printed by a boot whose own calls failed: {stdout}"
        );
        if json {
            let said = result(&out, "smix sim boot --json");
            assert_eq!(said["ok"], false, "{said}");
            assert_eq!(said["verified"], false, "{said}");
            let why = said["why"].as_str().expect("a reason");
            assert!(
                why.contains("is not reported as booted because")
                    && why.contains(LIST_FAILS)
                    && why.contains("still running"),
                "{why}"
            );
        }
        read += 1;
    }
    assert_eq!(read, 2);
}

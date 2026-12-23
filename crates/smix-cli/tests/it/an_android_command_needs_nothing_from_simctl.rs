//! A command on an Android device asks `xcrun simctl` nothing, and one
//! place has a use for its list: starting an emulator weighs what runs on
//! the machine, simulators included. There a list that fails is said as
//! what it is, and the boot goes on.
//!
//! `sim boot` of an emulator used to list the simulators twice, once for
//! the devices left behind and once for the room, and ended in simctl's
//! error when the list failed.

use super::a_boot_is_said_last::boots_then;
use super::a_boot_waits_for_its_services::NAMES_ITS_AVD;
use super::a_boot_weighs_only_this_run_s_emulators::emulators_in_the_process_table;
use super::a_device_change_is_read_back::{APP, Host};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{LIST_FAILS, SIMULATOR};
use super::every_command_answers_in_json::EMULATOR;

/// An adb serial of a made-up shape.
const PHONE: &str = "MADEUPSERIAL11";

/// The arm of an `xcrun` whose simulator list fails.
fn list_fails() -> String {
    format!("simctl\\ list*) echo '{LIST_FAILS}' >&2; exit 1;;")
}

/// The calls in which `xcrun` was asked for the simulators.
fn lists(host: &Host) -> usize {
    host.asked_xcrun()
        .iter()
        .filter(|l| l.starts_with("simctl list"))
        .count()
}

/// A host with one running emulator and one phone, whose simctl fails.
fn android_host(tag: &str) -> Host {
    let host = Host::new(tag);
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; \
         echo '{PHONE}\tdevice'; exit 0;;\n{NAMES_ITS_AVD}\n{}",
        boots_then(&host.at("gone"), ":")
    ));
    host.xcrun(&list_fails());
    host
}

fn register(host: &Host, args: &[&str]) {
    let mut line = vec!["sim", "register"];
    line.extend(args);
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

#[test]
fn a_running_emulator_is_booted_while_simctl_fails() {
    let host = android_host("no-simctl-boot");
    let out = host.run(&["sim", "boot", "--device", EMULATOR]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains(&format!("booted: {EMULATOR}")), "{said}");
    assert_eq!(host.asked_xcrun(), Vec::<String>::new(), "{said}");
}

/// Registered, its AVD is known, and the process table says it is up: it
/// adds nothing to weigh.
#[test]
fn a_registered_emulator_that_runs_is_booted_while_simctl_fails() {
    let host = Host::new("no-simctl-registered");
    let avd = format!("up-{}-avd", std::process::id());
    let port = 41_000 + u16::try_from(std::process::id() % 1000).expect("under 1000") * 2;
    let serial = format!("emulator-{port}");
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let _up = emulators_in_the_process_table(&host, &[(avd.clone(), port)]);
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;\n\
         *emu\\ avd\\ name*) echo '{avd}'; echo OK; exit 0;;\n{}",
        boots_then(&host.at("gone"), ":")
    ));
    host.xcrun(&list_fails());
    register(&host, &["up", "--device", &serial, "--kind", "emulator"]);
    let out = host.run(&["sim", "boot", "--device", "up"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains(&format!("booted: {serial}")), "{said}");
    assert_eq!(host.asked_xcrun(), Vec::<String>::new(), "{said}");
}

#[test]
fn a_command_on_an_android_device_does_not_ask_xcrun() {
    let commands: [&[&str]; 8] = [
        &["sim", "resolve"],
        &["sim", "log"],
        &["sim", "settings"],
        &["sim", "permission", "--app", APP, "camera", "grant"],
        &["sim", "terminate", "--app", APP],
        &["runner", "up", "--bundle", APP],
        &["run", "flow.yaml"],
        &["sim", "shutdown"],
    ];
    let mut ran = 0;
    let mut asked = Vec::new();
    for device in [EMULATOR, "made-up", "phone"] {
        for command in commands {
            let host = android_host("no-simctl");
            register(
                &host,
                &["made-up", "--device", EMULATOR, "--kind", "emulator"],
            );
            register(
                &host,
                &["phone", "--device", PHONE, "--kind", "physical-android"],
            );
            std::fs::write(
                host.at("flow.yaml"),
                format!("appId: {APP}\n---\n- launchApp\n"),
            )
            .expect("the temp dir is writable");
            let mut line = command.to_vec();
            line.extend(["--device", device]);
            let out = host.run(&line);
            let said = text(&out);
            assert!(
                !said.contains("error: unexpected argument") && !said.contains("Usage:"),
                "`smix {}` is no command line: {said}",
                line.join(" ")
            );
            if !host.asked_xcrun().is_empty() {
                asked.push(format!("{}: {:?}", line.join(" "), host.asked_xcrun()));
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 24);
    assert!(asked.is_empty(), "xcrun was asked by\n{}", asked.join("\n"));
}

/// An emulator that is off: the start is tried, and fails at once, where a
/// program that ran would be waited for.
fn an_emulator_that_is_off(tag: &str) -> Host {
    let host = Host::new(tag);
    host.adb("devices*) echo 'List of devices attached'; exit 0;;");
    let emulator = host.dir.path().join("sdk/emulator/emulator");
    std::fs::create_dir_all(&emulator).expect("the temp dir is writable");
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join("off-avd.ini"), "").expect("the temp dir is writable");
    register(
        &host,
        &[
            "off",
            "--device",
            "emulator-5996",
            "--kind",
            "emulator",
            "--avd",
            "off-avd",
        ],
    );
    host
}

#[test]
fn starting_an_emulator_lists_the_simulators_once_and_goes_on_when_the_list_fails() {
    for fails in [false, true] {
        let host = an_emulator_that_is_off("room-unlisted");
        host.xcrun(&if fails {
            list_fails()
        } else {
            "simctl\\ list*) echo '{\"devices\":{}}'; exit 0;;".to_string()
        });
        let out = host.run(&["sim", "boot", "--device", "off"]);
        let said = text(&out);
        assert!(
            said.contains("spawn adb failed"),
            "the emulator was never started: {said}"
        );
        assert_eq!(lists(&host), 1, "{:?}", host.asked_xcrun());
        // off a Mac a list that fails is of no simulators
        let noted = fails && cfg!(target_os = "macos");
        for part in [
            "note: running simulators are not counted",
            "neither the memory they hold nor whether one is a Vision Pro or an Apple TV",
        ] {
            assert_eq!(said.contains(part), noted, "`{part}`: {said}");
        }
        assert_eq!(said.contains(LIST_FAILS), noted, "{said}");
    }
}

/// The arm of an `xcrun` that lists these running simulators, each a UDID
/// and a device type.
fn lists_booted(simulators: &[(String, &str)]) -> String {
    let rows: Vec<_> = simulators
        .iter()
        .map(|(udid, kind)| {
            serde_json::json!({
                "udid": udid,
                "name": "stand-in",
                "state": "Booted",
                "isAvailable": true,
                "deviceTypeIdentifier":
                    format!("com.apple.CoreSimulator.SimDeviceType.{kind}"),
            })
        })
        .collect();
    let list = serde_json::json!({
        "devices": { "com.apple.CoreSimulator.SimRuntime.iOS-26-0": rows }
    });
    format!("simctl\\ list*) echo '{list}'; exit 0;;")
}

/// The simulators simctl does list are in the weighing: one that runs
/// alone, and enough others to fill the test host's 64 GiB, each refuse
/// the boot by name.
#[test]
fn an_emulator_is_not_started_beside_simulators_that_leave_no_room() {
    let made_up = |n: usize| format!("5A5A5A5A-0000-4000-8000-00000000B0{n:02}");
    let tv = vec![(made_up(0), "Apple-TV-4K-3rd-generation-4K")];
    let phones: Vec<_> = (1..=7).map(|n| (made_up(n), "iPhone-16")).collect();
    let cases = [
        (tv, "is running, and it runs alone"),
        (phones, "running devices hold about 63 of a 64 GiB budget"),
    ];
    let mut refused = 0;
    for (simulators, why) in cases {
        let host = an_emulator_that_is_off("room-taken");
        host.xcrun(&lists_booted(&simulators));
        let out = host.run(&["sim", "boot", "--device", "off"]);
        let said = text(&out);
        assert!(
            !said.contains("spawn adb failed"),
            "the emulator was started: {said}"
        );
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("not booting") && said.contains(why), "{said}");
        for (udid, _) in &simulators {
            assert!(said.contains(udid.as_str()), "{udid} is not named: {said}");
        }
        refused += 1;
    }
    assert_eq!(refused, 2);
}

/// A host whose simctl fails, with a ledger that names a simulator.
fn with_a_simulator_s_ledger(tag: &str) -> Host {
    let host = android_host(tag);
    let leases = host.machine.join("leases");
    std::fs::create_dir_all(&leases).expect("the temp dir is writable");
    let row = serde_json::json!({
        "deviceId": SIMULATOR,
        "holder": {
            "pid": std::process::id(),
            "startedAt": "Thu Jan  1 00:00:00 1970",
            "cmd": "the test",
        },
        "acquiredAt": "2026-11-29T00:00:00+00:00",
        "heartbeatAt": "2026-11-29T00:00:00+00:00",
        "resources": [],
    });
    std::fs::write(leases.join(format!("{SIMULATOR}.json")), row.to_string())
        .expect("the temp dir is writable");
    host
}

/// Whether the simulator is still here is simctl's to say; a list that
/// fails is said once and stops nothing, `lease prune` included, which
/// asks again for itself.
#[test]
fn a_simulator_s_ledger_is_looked_up_and_a_list_that_fails_is_said_once() {
    let commands: [&[&str]; 3] = [
        &["sim", "resolve", "--device", EMULATOR],
        &["lease", "prune"],
        &["lease", "prune", "--dry-run"],
    ];
    let mut ran = 0;
    for command in commands {
        let host = with_a_simulator_s_ledger("simulator-ledger");
        let out = host.run(command);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{said}");
        assert_eq!(lists(&host), 1, "{:?}", host.asked_xcrun());
        for part in ["could not check whether the simulators", LIST_FAILS] {
            assert_eq!(said.matches(part).count(), 1, "`{part}` in: {said}");
        }
        ran += 1;
    }
    assert_eq!(ran, 3);
}

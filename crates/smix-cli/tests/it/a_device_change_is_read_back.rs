//! The `sim` commands about a device's existence, power and apps read what
//! they changed back before they say it is so.
//!
//! `sim boot` printed `booted:` as soon as an emulator had answered for ten
//! seconds and then made more adb calls of its own; an emulator that left
//! adb in between was reported as booted by a command that then failed, or
//! by one that exited 0 a second before the next command found no device.
//! `sim uninstall`, `sim terminate` and `sim install` printed what they had
//! asked for. Each now reads the device once more and says what it read.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use std::process::Output;

use super::a_changed_state_is_read_back::changes;

const APP: &str = "com.example.app";

/// A stand-in `adb` in its own SDK: `arms` are `case` arms over the whole
/// argument line, tried in order; anything else is taken and prints
/// nothing. Every call is appended to `adb.log`.
struct Host {
    dir: tempfile::TempDir,
    machine: std::path::PathBuf,
}

impl Host {
    fn new(tag: &str) -> Self {
        Self {
            dir: tempfile::tempdir().expect("a temp dir is available in tests"),
            machine: machine(tag),
        }
    }

    fn with_adb(tag: &str, arms: &str) -> Self {
        let host = Self::new(tag);
        host.adb(arms);
        host
    }

    /// Write the stand-in `adb` with these arms.
    fn adb(&self, arms: &str) {
        let tools = self.dir.path().join("sdk").join("platform-tools");
        std::fs::create_dir_all(&tools).expect("the temp dir is writable");
        executable(
            &tools.join("adb"),
            &format!(
                "#!/bin/sh\n\
                 echo \"$*\" >> '{log}'\n\
                 case \"$*\" in\n\
                 {arms}\n\
                 *) exit 0;;\n\
                 esac\n",
                log = self.dir.path().join("adb.log").display()
            ),
        );
    }

    fn at(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    fn run(&self, args: &[&str]) -> Output {
        let sdk = self.dir.path().join("sdk");
        let path = format!(
            "{}:{}",
            sdk.join("platform-tools").display(),
            std::env::var("PATH").expect("PATH is set")
        );
        smix(&self.machine, args)
            .env("PATH", path)
            .env("ANDROID_HOME", &sdk)
            .env("ANDROID_AVD_HOME", self.dir.path().join("avd"))
            .env("HOME", &self.machine)
            .env("SMIX_DEVICE_BUDGET_GIB", "64")
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("SMIX_SIMS_JSON")
            .env_remove("SMIX_DEVICE")
            .env_remove("SMIX_BOOT_LOCK")
            .env_remove("SMIX_UNLOCK_PIN")
            .env_remove("SMIX_DEVICE_HOLD")
            .current_dir(self.dir.path())
            .output()
            .expect("smix runs")
    }

    fn asked(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("adb.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.machine);
    }
}

fn listed() -> String {
    format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;")
}

const OFFLINE: &str = "echo 'error: device offline' >&2; exit 1";

/// The arms of an emulator that says it is booted, from kernel `id-a`,
/// until smix has made a call of its own after the boot (a `dumpsys` or a
/// settings read); from then on a boot reading is answered by `later`.
fn boots_then(host_gone: &str, later: &str) -> String {
    format!(
        "*boot_id*) if [ -e '{host_gone}' ]; then {later}; fi; echo 1; echo id-a; exit 0;;\n\
         *dumpsys*|*settings\\ list*) touch '{host_gone}'; exit 0;;\n\
         *emu\\ network\\ status*) echo 'download speed: 0 bits/s'; \
         echo 'upload speed: 0 bits/s'; echo 'minimum latency: 0 ms'; \
         echo 'maximum latency: 0 ms'; echo OK; exit 0;;"
    )
}

/// What a result that changes state carries, whatever it says.
fn result(out: &Output, what: &str) -> serde_json::Value {
    let said = object(out, what);
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["after", "before", "device", "ok", "verb", "verified", "why"],
        "`{what}`: {said}"
    );
    said
}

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
    let readings = boot_readings(&asked);
    assert!(
        readings.len() >= 11,
        "the wait did not read the emulator for ten seconds ({} readings): {asked:?}\n{}",
        readings.len(),
        text(&out)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("booted:"),
        "`booted:` was printed for an emulator that had left adb: {stdout}"
    );
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], false, "{said}");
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
        "{}\n{}",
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

/// The result of a command that exited 0, with the device it acted on.
fn done(host: &Host, args: &[&str]) -> serde_json::Value {
    let mut line = args.to_vec();
    line.push("--json");
    let out = host.run(&line);
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}\nadb was asked:\n{}",
        text(&out),
        host.asked().join("\n")
    );
    let said = result(&out, &what);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], args[..2].join(" "), "`{what}`: {said}");
    said
}

fn emulator() -> serde_json::Value {
    serde_json::json!({ "id": EMULATOR, "kind": "emulator" })
}

/// What `said` reports about being read back, checked against `want`:
/// `Ok(())` is verified, `Err(part)` unverified with `part` in the reason.
fn read_back(said: &serde_json::Value, want: Result<(), &str>) {
    match want {
        Ok(()) => {
            assert_eq!(said["verified"], true, "{said}");
            assert!(said["why"].is_null(), "{said}");
        }
        Err(part) => {
            assert_eq!(said["verified"], false, "{said}");
            assert!(
                said["why"].as_str().is_some_and(|why| why.contains(part)),
                "the reason does not say `{part}`: {said}"
            );
        }
    }
}

#[test]
fn an_uninstall_is_read_back_from_the_package_list() {
    let cases = [
        (format!("echo 'package:{APP}'; exit 0"), Err("still lists")),
        ("exit 0".to_string(), Ok(())),
        (OFFLINE.to_string(), Err("device offline")),
    ];
    let mut read = 0;
    for (lists, want) in cases {
        let host = Host::with_adb(
            "uninstall",
            &format!("{}\n*pm\\ list\\ packages*) {lists};;", listed()),
        );
        let said = done(
            &host,
            &["sim", "uninstall", "--device", EMULATOR, "--app", APP],
        );
        assert_eq!(said["device"], emulator(), "{said}");
        read_back(&said, want);
        let asked = host.asked();
        let at = |what: &str| asked.iter().position(|l| l.contains(what));
        assert!(
            at(" uninstall ").is_some() && at(" uninstall ") < at("pm list packages"),
            "the package list was not read after the uninstall: {asked:?}"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

#[test]
fn a_terminate_is_read_back_from_the_process_list() {
    let cases = [
        ("echo 4242; exit 0", Err("still running")),
        ("exit 1", Ok(())),
        (OFFLINE, Err("device offline")),
    ];
    let mut read = 0;
    for (pidof, want) in cases {
        let host = Host::with_adb("terminate", &format!("{}\n*pidof*) {pidof};;", listed()));
        let said = done(
            &host,
            &["sim", "terminate", "--device", EMULATOR, "--app", APP],
        );
        assert_eq!(said["device"], emulator(), "{said}");
        read_back(&said, want);
        let asked = host.asked();
        let at = |what: &str| asked.iter().position(|l| l.contains(what));
        assert!(
            at("force-stop").is_some() && at("force-stop") < at("pidof"),
            "the process list was not read after the stop: {asked:?}"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// An install is read back from where the package manager keeps the
/// package: every install, a reinstall included, puts it in a new place.
#[test]
fn an_install_is_read_back_from_where_the_package_now_lives() {
    let was = format!("package:/data/app/~~one==/{APP}-aa==/base.apk={APP}");
    let now = format!("package:/data/app/~~two==/{APP}-bb==/base.apk={APP}");
    let other = "package:/system/app/Other/Other.apk=com.example.other";
    let cases = [(now.as_str(), Ok(())), (was.as_str(), Err("same place"))];
    let mut read = 0;
    for (after, want) in cases {
        let host = Host::new("install");
        let installed = host.at("installed");
        host.adb(&format!(
            "{}\n\
             *pm\\ list\\ packages\\ -f*) echo '{other}'; \
             if [ -e '{installed}' ]; then echo '{after}'; else echo '{was}'; fi; exit 0;;\n\
             *\\ install\\ *) touch '{installed}'; echo Success; exit 0;;",
            listed()
        ));
        let apk = host.at("app.apk");
        std::fs::write(&apk, b"not read by a stand-in adb").expect("the temp dir is writable");
        let said = done(&host, &["sim", "install", "--device", EMULATOR, &apk]);
        assert_eq!(said["device"], emulator(), "{said}");
        read_back(&said, want);
        if want.is_ok() {
            assert_eq!(said["after"]["app"], APP, "{said}");
        }
        read += 1;
    }
    assert_eq!(read, 2);
}

/// The registry is what `sim register`, `sim allow-destructive` and
/// `sim unregister` change, and what each reads again before it answers.
#[test]
fn a_registration_is_read_back_from_the_registry() {
    let host = Host::with_adb(
        "registry",
        "devices*) echo 'List of devices attached'; exit 0;;",
    );
    let phone = serde_json::json!({ "id": "MADEUPSERIAL01", "kind": "physical-android" });
    let said = done(
        &host,
        &[
            "sim",
            "register",
            "made-up-phone",
            "--device",
            "MADEUPSERIAL01",
            "--kind",
            "physical-android",
        ],
    );
    read_back(&said, Ok(()));
    assert_eq!(said["device"], phone, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "alias": "made-up-phone", "destructiveAllowed": false }),
        "{said}"
    );

    let said = done(
        &host,
        &["sim", "allow-destructive", "--device", "made-up-phone"],
    );
    read_back(&said, Ok(()));
    assert_eq!(said["device"], phone, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "alias": "made-up-phone", "destructiveAllowed": true }),
        "{said}"
    );

    let said = done(&host, &["sim", "unregister", "made-up-phone"]);
    read_back(&said, Ok(()));
    assert_eq!(said["device"], phone, "{said}");
    assert!(said["after"].is_null(), "{said}");
    let listed = host.run(&["sim", "list", "--registered", "--json"]);
    assert!(
        !String::from_utf8_lossy(&listed.stdout).contains("made-up-phone"),
        "{}",
        text(&listed)
    );
}

fn reason_of(verb: &str) -> &'static str {
    let row = changes::ALL
        .iter()
        .find(|row| row.verb == verb)
        .unwrap_or_else(|| panic!("`{verb}` is not in the table"));
    match row.readback {
        changes::Readback::Unread(why) | changes::Readback::InPart(why) => why,
        changes::Readback::Read => panic!("`{verb}` is read back and has no reason"),
    }
}

/// What a URL opens is not smix's to judge; the app in front afterwards
/// is what it can report.
#[test]
fn an_opened_url_says_the_table_s_reason_and_who_is_in_front() {
    let host = Host::with_adb(
        "openurl",
        &format!(
            "{}\n*dumpsys\\ activity\\ activities*) \
             echo '  ResumedActivity: ActivityRecord{{27c287f u0 {APP}/.Main t12}}'; exit 0;;",
            listed()
        ),
    );
    let said = done(
        &host,
        &["sim", "openurl", "--device", EMULATOR, "example://made-up"],
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("sim openurl"), "{said}");
    assert_eq!(said["after"], serde_json::json!({ "front": APP }), "{said}");
}

/// Android's app data cannot be read from outside, so the clear is done
/// and says the table's reason.
#[test]
fn cleared_data_on_android_says_the_table_s_reason() {
    let host = Host::with_adb(
        "clear-data",
        &format!("{}\n*pm\\ clear*) echo Success; exit 0;;", listed()),
    );
    let said = done(
        &host,
        &["sim", "clear-data", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(said["device"], emulator(), "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("sim clear-data"), "{said}");
    let asked = host.asked();
    assert_eq!(
        asked.iter().filter(|l| l.contains("pm clear")).count(),
        1,
        "{asked:?}"
    );
}

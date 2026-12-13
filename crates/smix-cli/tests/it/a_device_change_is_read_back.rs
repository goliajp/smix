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

pub(super) const APP: &str = "com.example.app";

/// Stand-ins for the host tools, each a `case` over its whole argument line:
/// `arms` are tried in order, anything else prints nothing. `adb` sits in an
/// SDK of its own and logs every call to `adb.log`, `xcrun` to `xcrun.log`;
/// the adb server asked is one nobody listens on, never the machine's.
pub(super) struct Host {
    pub(super) dir: tempfile::TempDir,
    pub(super) machine: super::scratch::Scratch,
    adb_server: super::nobody_listens::NobodyListens,
}

impl Host {
    pub(super) fn new(tag: &str) -> Self {
        Self {
            dir: super::no_adb_sdk::dir_with_failing_adb(),
            machine: machine(tag),
            adb_server: super::nobody_listens::nobody_listens(),
        }
    }

    pub(super) fn with_adb(tag: &str, arms: &str) -> Self {
        let host = Self::new(tag);
        host.adb(arms);
        host
    }

    fn tool(&self, dir: &std::path::Path, name: &str, arms: &str) {
        std::fs::create_dir_all(dir).expect("the temp dir is writable");
        executable(
            &dir.join(name),
            &format!(
                "#!/bin/sh\n\
                 echo \"$*\" >> '{log}'\n\
                 case \"$*\" in\n\
                 {arms}\n\
                 *) exit 0;;\n\
                 esac\n",
                log = self.dir.path().join(format!("{name}.log")).display()
            ),
        );
    }

    /// Write the stand-in `adb` with these arms.
    pub(super) fn adb(&self, arms: &str) {
        let tools = self.dir.path().join("sdk").join("platform-tools");
        self.tool(&tools, "adb", arms);
    }

    /// Write the stand-in `xcrun` with these arms.
    pub(super) fn xcrun(&self, arms: &str) {
        self.tool(&self.dir.path().join("bin"), "xcrun", arms);
    }

    pub(super) fn at(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    pub(super) fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("smix runs")
    }

    /// `smix` with these arguments, set to meet only the stand-ins.
    pub(super) fn command(&self, args: &[&str]) -> std::process::Command {
        let sdk = self.dir.path().join("sdk");
        let path = format!(
            "{}:{}:{}",
            sdk.join("platform-tools").display(),
            self.dir.path().join("bin").display(),
            std::env::var("PATH").expect("PATH is set")
        );
        let mut command = smix(&self.machine, args);
        command
            .env("PATH", path)
            .env("ANDROID_HOME", &sdk)
            .env("ANDROID_AVD_HOME", self.dir.path().join("avd"))
            .env("ANDROID_ADB_SERVER_PORT", &self.adb_server)
            .env("HOME", &self.machine)
            .env("SMIX_DEVICE_BUDGET_GIB", "64")
            // other tests' stand-in emulators run in the real process table beside this one
            .env("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY", "1")
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("SMIX_SIMS_JSON")
            .env_remove("SMIX_DEVICE")
            .env_remove("SMIX_BOOT_LOCK")
            .env_remove("SMIX_UNLOCK_PIN")
            .env_remove("SMIX_DEVICE_HOLD")
            .env_remove("SMIX_DEFAULT_LOCALE")
            .current_dir(self.dir.path());
        command
    }

    fn calls(&self, tool: &str) -> Vec<String> {
        let log = std::fs::read_to_string(self.dir.path().join(format!("{tool}.log")));
        log.map_or_else(|_| Vec::new(), |l| l.lines().map(str::to_string).collect())
    }

    /// Every call `adb` was given, in order.
    pub(super) fn asked(&self) -> Vec<String> {
        self.calls("adb")
    }

    /// Every call `xcrun` was given, in order.
    pub(super) fn asked_xcrun(&self) -> Vec<String> {
        self.calls("xcrun")
    }
}

pub(super) fn listed() -> String {
    format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;")
}

pub(super) const OFFLINE: &str = "echo 'error: device offline' >&2; exit 1";

/// What a result that changes state carries, whatever it says.
pub(super) fn result(out: &Output, what: &str) -> serde_json::Value {
    let said = object(out, what);
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    // a result that is not ok says whose failure it is, and no other does
    assert_eq!(said["cause"].is_string(), said["ok"] == false, "{said}");
    keys.retain(|key| *key != "cause");
    assert_eq!(
        keys,
        ["after", "before", "device", "ok", "verb", "verified", "why"],
        "`{what}`: {said}"
    );
    said
}

/// The result of a command that exited 0, with the device it acted on.
pub(super) fn done(host: &Host, args: &[&str]) -> serde_json::Value {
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
pub(super) fn read_back(said: &serde_json::Value, want: Result<(), &str>) {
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
        // the stand-in takes any call, so the order is read off its log
        let asked = host.asked();
        let listings: Vec<usize> = asked
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains("pm list packages -f"))
            .map(|(at, _)| at)
            .collect();
        let install = asked
            .iter()
            .position(|l| l.contains(" install "))
            .unwrap_or_else(|| panic!("adb was never asked to install: {asked:?}"));
        assert_eq!(listings.len(), 2, "{asked:?}");
        assert!(
            listings[0] < install && install < listings[1],
            "the package list was not read once before the install and once after: {asked:?}"
        );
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

pub(super) fn reason_of(verb: &str) -> &'static str {
    let row = changes::ALL
        .iter()
        .find(|row| row.verb == verb)
        .unwrap_or_else(|| panic!("`{verb}` is not in the table"));
    match row.readback {
        changes::Readback::Unread(why) | changes::Readback::InPart(why) => why,
        changes::Readback::Read | changes::Readback::ReadAt(_) => {
            panic!("`{verb}` is read back and has no reason")
        }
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
    assert!(
        reason_of("sim openurl").contains("on Android"),
        "the reason promises the app in front on every platform, and only Android reads it"
    );

    // nothing resumed is what was read, and is said as that
    let host = Host::with_adb("openurl-nothing", &listed());
    let said = done(
        &host,
        &["sim", "openurl", "--device", EMULATOR, "example://made-up"],
    );
    assert_eq!(
        said["after"],
        serde_json::json!({ "front": null }),
        "{said}"
    );

    // a read that failed is not "nothing in front": it is said, with why
    let host = Host::with_adb(
        "openurl-unread",
        &format!(
            "{}\n*dumpsys\\ activity\\ activities*) {OFFLINE};;",
            listed()
        ),
    );
    let out = host.run(&["sim", "openurl", "--device", EMULATOR, "example://made-up"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("was not read") && stderr.contains("device offline"),
        "the failed read of the app in front was not said: {}",
        text(&out)
    );
    let said = done(
        &host,
        &["sim", "openurl", "--device", EMULATOR, "example://made-up"],
    );
    assert!(said["after"].is_null(), "{said}");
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

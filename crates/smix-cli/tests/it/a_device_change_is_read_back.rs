//! The `sim` commands about a device's existence, power and apps read what
//! they changed back before they say it is so.
//!
//! `sim boot` printed `booted:` as soon as an emulator had answered for ten
//! seconds and then made more adb calls of its own; an emulator that left
//! adb in between was reported as booted by a command that then failed, or
//! by one that exited 0 a second before the next command found no device.
//! `sim uninstall`, `sim terminate` and `sim install` printed what they had
//! asked for. Each now reads the device once more and says what it read.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use std::process::Output;

pub(super) use super::read_back_results::{done, result};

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

    /// Write a stand-in for the SDK's `emulator` that logs its call and ends.
    pub(super) fn emulator(&self) {
        let dir = self.dir.path().join("sdk").join("emulator");
        self.tool(&dir, "emulator", "");
    }

    /// Write the stand-in `xcrun` with these arms.
    pub(super) fn xcrun(&self, arms: &str) {
        self.tool(&self.dir.path().join("bin"), "xcrun", arms);
    }

    /// Write a stand-in `lsof` that prints nothing.
    pub(super) fn lsof_that_finds_nothing(&self) {
        self.tool(&self.dir.path().join("bin"), "lsof", "");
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
            super::xcrun_stand_in::host_path()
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

    /// Every call the stand-in `emulator` was given, in order.
    pub(super) fn asked_emulator(&self) -> Vec<String> {
        self.calls("emulator")
    }

    /// Every call `xcrun` was given, in order.
    pub(super) fn asked_xcrun(&self) -> Vec<String> {
        self.calls("xcrun")
    }
}

pub(super) fn listed() -> String {
    format!("devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;")
}

/// The arms a launch or stop read asks beyond the activity manager and
/// `pidof`: the user in front is 0, every app process runs for it, and ps
/// lists no process under another name of a package.
pub(super) const USERS: &str = "*get-current-user*) echo 0; exit 0;;\n\
     *ps\\ -A\\ -o\\ NAME*) echo NAME; exit 0;;\n\
     *ps\\ -o\\ USER=*) echo u0_a187; exit 0;;";

pub(super) const OFFLINE: &str = "echo 'error: device offline' >&2; exit 1";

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
    use super::a_read_back_says_how_long_it_looked::Looked::ByVerb;
    // a look that failed ends the read, which still says how long it took
    let cases = [
        ("echo 4242; exit 0", Err("still has a process"), ByVerb),
        ("exit 1", Ok(()), ByVerb),
        (OFFLINE, Err("device offline"), ByVerb),
    ];
    let mut read = 0;
    for (pidof, want, looked) in cases {
        let host = Host::with_adb(
            "terminate",
            &format!("{}\n*pidof*) {pidof};;\n{USERS}", listed()),
        );
        let args = ["sim", "terminate", "--device", EMULATOR, "--app", APP];
        let said = super::read_back_results::done_as(&host, &args, looked);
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

pub(super) use super::a_changed_state_is_read_back::reason_of;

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

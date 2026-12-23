//! `cleanup --orphans` asks whether a device runs of the tool that lists
//! devices of its kind, and after it acted asks again what is left.
//!
//! Each test has a machine directory of its own and an `xcrun` of its own
//! that counts how often it was asked for the list, so a list can answer
//! for the cleanup and fail for the look taken afterwards. No device is
//! behind any of it; every identifier is of a made-up shape.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{executable, host_tools};
use super::host_state_is_read_back::a_process_that_has_ended;
use serde_json::{Value, json};
use smix_lease::environment::EnvChange;
use smix_lease::store::LeaseDir;
use std::process::Output;

pub(super) const SIMULATOR: &str = "0D0D0D0D-1111-2222-3333-AAAAAAAAAAAA";
pub(super) const PHONE: &str = "MADEUPSERIAL09";
pub(super) const NO_KIND: &str = "MADEUP-OF-NO-KIND-10";

pub(super) struct Place {
    machine: super::scratch::Scratch,
    tools: tempfile::TempDir,
    sdk: std::path::PathBuf,
}

/// A machine whose `xcrun` lists [`SIMULATOR`] in `state` the first
/// `answers` times it is asked and fails every time after, sets an
/// appearance and reads it back as what was last set.
pub(super) fn place(tag: &str, state: &str, answers: usize) -> Place {
    let machine = machine(tag);
    let tools = tempfile::tempdir().expect("a temp dir is available in tests");
    let (_, sdk) = host_tools(tools.path());
    executable(
        &tools.path().join("xcrun"),
        &format!(
            "#!/bin/sh\n\
             here=$(dirname \"$0\")\n\
             case \"$*\" in\n\
             'simctl list devices -j')\n\
             echo asked >> \"$here/listed\"\n\
             if [ $(($(wc -l < \"$here/listed\"))) -gt {answers} ]; then\n\
             echo 'simctl: the device list is not available' >&2; exit 1\n\
             fi\n\
             echo '{{\"devices\":{{\"com.apple.CoreSimulator.SimRuntime.iOS-26-5\":[{{\
             \"udid\":\"{SIMULATOR}\",\"name\":\"stand-in phone\",\"state\":\"{state}\",\
             \"isAvailable\":true,\
             \"deviceTypeIdentifier\":\"com.apple.CoreSimulator.SimDeviceType.iPhone-16\"}}]}}}}';;\n\
             'simctl ui {SIMULATOR} appearance') cat \"$here/appearance\";;\n\
             'simctl ui {SIMULATOR} appearance '*) echo \"$5\" > \"$here/appearance\";;\n\
             *) echo \"this xcrun was not expected to be asked: $*\" >&2; exit 64;;\n\
             esac\n"
        ),
    );
    Place {
        machine,
        tools,
        sdk,
    }
}

impl Place {
    pub(super) fn smix(&self, args: &[&str]) -> Output {
        let path = format!(
            "{}:{}",
            self.tools.path().display(),
            super::xcrun_stand_in::host_path()
        );
        let mut c = smix(&self.machine, args);
        c.env("PATH", path)
            .env("ANDROID_HOME", &self.sdk)
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("SMIX_SIMS_JSON")
            .env_remove("SMIX_OWNER")
            .env("SMIX_IDLE_DEVICE_SECS", "0")
            .env("HOME", &*self.machine)
            .current_dir(self.tools.path());
        c.output().expect("smix runs")
    }

    fn leases(&self) -> LeaseDir {
        LeaseDir::at(self.machine.join("leases"))
    }

    /// A ledger for `id`: a run that has ended left its appearance changed.
    pub(super) fn a_setting_left_changed(&self, id: &str) {
        let change = EnvChange {
            setting: "appearance".into(),
            before: "light".into(),
            app: None,
        };
        smix_lease::environment::record(&self.leases(), id, change).expect("record the setting");
        smix_lease::store::set_holder(&self.leases(), id, a_process_that_has_ended())
            .expect("name its holder");
    }

    /// A ledger for `id` whose holder is this test, which still runs.
    pub(super) fn a_setting_held_by_this_test(&self, id: &str) {
        self.a_setting_left_changed(id);
        smix_lease::store::set_holder(&self.leases(), id, smix_lease::holder::identify_self())
            .expect("name its holder");
    }

    pub(super) fn changed(&self, id: &str) -> usize {
        smix_lease::environment::recorded(&self.leases(), id)
            .expect("the ledger reads")
            .len()
    }

    /// How often this machine's `xcrun` was asked for the list.
    fn listings(&self) -> usize {
        std::fs::read_to_string(self.tools.path().join("listed"))
            .map_or(0, |asked| asked.lines().count())
    }
}

/// The one object on stdout, which is all that is on it.
pub(super) fn object(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not one JSON object ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn line<'a>(said: &'a str, starts: &str) -> &'a str {
    said.lines()
        .find(|line| line.starts_with(starts))
        .unwrap_or_else(|| panic!("no line starts `{starts}`: {said}"))
}

/// On a machine whose simulators cannot be listed, a phone and a device of
/// no known kind are not asked of simctl: their settings are left and that
/// is said by name, the command exits 0, and their ledgers stay.
#[test]
fn a_phone_is_not_asked_of_the_simulator_list() {
    let place = place("orphans-phone", "Shutdown", 0);
    let registered = place.smix(&[
        "sim",
        "register",
        "made-up-phone",
        "--device",
        PHONE,
        "--kind",
        "physical-android",
    ]);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    place.a_setting_left_changed(PHONE);
    place.a_setting_left_changed(NO_KIND);

    let out = place.smix(&["cleanup", "--orphans", "--json"]);
    let said = text(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "a device simctl would never list failed the cleanup: {said}"
    );
    let mut walked = 0;
    for (id, why) in [
        (PHONE, "registered as a physical device"),
        (NO_KIND, "what kind of device"),
    ] {
        let left = line(&said, &format!("left {id}'s settings as they are: "));
        assert!(
            left.contains(why) && left.contains("was not read"),
            "why {id} was left is not said: {left}"
        );
        assert!(
            left.contains("appearance was \"light\""),
            "what the setting was before is not said: {left}"
        );
        assert_eq!(place.changed(id), 1, "{id}'s ledger lost its row");
        walked += 1;
    }
    assert_eq!(walked, 2);
    assert!(
        !said.contains("simctl could not list"),
        "the simulator list was asked about a device it never has: {said}"
    );
    let result = object(&out);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verified"], true, "{result}");
    assert_eq!(
        result["after"],
        json!({ "devices": 0, "settings": 0 }),
        "{result}"
    );
}

/// A running simulator a killed run left changed is put back, and the look
/// taken afterwards counts nothing left: the result has both counts.
#[test]
fn a_setting_put_back_is_counted_gone_by_the_look_taken_afterwards() {
    let place = place("orphans-put-back", "Booted", LISTINGS);
    std::fs::write(place.tools.path().join("appearance"), "dark\n").expect("write");
    place.a_setting_left_changed(SIMULATOR);

    let out = place.smix(&["cleanup", "--orphans", "--json"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    line(&said, &format!("put back {SIMULATOR}: 1 setting(s)"));
    let now = std::fs::read_to_string(place.tools.path().join("appearance")).expect("read");
    assert_eq!(now.trim(), "light", "the simulator was not set back");
    assert_eq!(place.changed(SIMULATOR), 0, "the ledger still lists it");
    assert_eq!(
        object(&out),
        json!({
            "ok": true, "device": null, "verb": "cleanup", "before": null,
            "after": { "devices": 0, "settings": 0 },
            "verified": true, "why": null, "readOutcome": "matched", "settingsLeft": [],
        }),
    );
    // for the cleanup alone: afterwards no ledger has a setting left to ask about
    assert_eq!(place.listings(), 1, "{said}");
}

/// How often one `cleanup --orphans` that reclaims no device (the idle
/// limit is off) and leaves a simulator's settings as they are asks for the
/// list: before it acts, and after.
pub(super) const LISTINGS: usize = 2;

/// The list answers for the cleanup, which finds the simulator off and
/// leaves it, and fails for the look afterwards: the cleanup did what it
/// was asked, and what is left was not read.
#[test]
fn a_list_that_fails_after_the_cleanup_is_an_unverified_result() {
    let place = place("orphans-unread-after", "Shutdown", LISTINGS - 1);
    place.a_setting_left_changed(SIMULATOR);

    let out = place.smix(&["cleanup", "--orphans", "--json"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(place.listings(), LISTINGS, "{said}");
    let result = object(&out);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verified"], false, "{result}");
    assert!(result["after"].is_null(), "{result}");
    let why = result["why"].as_str().expect("a reason");
    assert!(
        why.contains("could not be read after the cleanup")
            && why.contains(SIMULATOR)
            && why.contains("simctl could not list the simulators"),
        "the reason does not name the device and the list: {why}"
    );
    assert_eq!(place.changed(SIMULATOR), 1, "the ledger lost its row");
}

/// The list fails for the cleanup itself: exit 1, the reason on stderr,
/// and with `--json` the object every failing command prints.
#[test]
fn a_list_that_fails_for_the_cleanup_prints_the_failure_object() {
    let place = place("orphans-unread", "Shutdown", 0);
    place.a_setting_left_changed(SIMULATOR);

    let out = place.smix(&["cleanup", "--orphans", "--json"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let unread = line(
        &stderr,
        &format!("could not put back {SIMULATOR}'s settings: "),
    );
    assert!(
        unread.contains("simctl could not list the simulators"),
        "{unread}"
    );
    // the row the command read and kept stays in the ledger, so the result
    // of the run that failed names it: `{ "ok": false, "verb" }` alone
    // left a reader of stdout with nothing of what was kept
    let mut result = object(&out);
    let row_why = result["settingsLeft"][0]["why"].take();
    assert_eq!(
        row_why
            .as_str()
            .map(|w| w.contains("simctl could not list the simulators")),
        Some(true),
        "{row_why}"
    );
    assert_eq!(
        result,
        json!({
            "ok": false, "cause": "unknown", "device": null, "verb": "cleanup",
            "before": null, "after": null,
            "verified": false,
            "why": "1 thing(s) could not be closed or put back; each is said above",
            "readOutcome": "unread",
            "settingsLeft": [{
                "device": SIMULATOR, "kind": "simulator", "reason": "running-unread",
                "why": null,
            }],
        })
    );
    assert_eq!(place.changed(SIMULATOR), 1, "the ledger lost its row");
    assert_eq!(
        place.listings(),
        1,
        "nothing was done, and the list was read again"
    );
}

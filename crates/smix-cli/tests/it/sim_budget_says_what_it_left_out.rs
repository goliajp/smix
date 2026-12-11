//! `sim budget` says when `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` is in
//! effect, and names the running emulators it left out of the count.
//!
//! Memory is shared by every emulator on the machine, so a budget that
//! counted one AVD home's emulators and said nothing reads as a machine
//! with more room than it has.

use super::a_boot_weighs_only_this_run_s_emulators::{OTHERS, another_run_s_emulators};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use serde_json::Value;

/// The serial each stand-in of `prefix` runs as, read from the process
/// table the way the budget reads it.
fn serials_of(prefix: &str) -> Vec<String> {
    let mut serials: Vec<String> = smix_adb::emulator_processes()
        .iter()
        .filter(|p| p.avd.starts_with(prefix))
        .filter_map(smix_adb::EmulatorProcess::serial)
        .collect();
    serials.sort();
    serials
}

/// The entries of `notCounted` whose AVD is one of `prefix`'s, sorted by
/// serial.
fn not_counted_of(said: &Value, prefix: &str) -> Vec<(String, String)> {
    let all = said["notCounted"].as_array().expect("notCounted is a list");
    let mut of: Vec<(String, String)> = all
        .iter()
        .filter(|e| e["avd"].as_str().is_some_and(|a| a.starts_with(prefix)))
        .map(|e| {
            let serial = e["serial"].as_str().expect("a stand-in has a port");
            (serial.to_string(), e["avd"].as_str().unwrap().to_string())
        })
        .collect();
    of.sort();
    of
}

#[test]
fn sim_budget_names_the_emulators_another_avd_home_runs() {
    let host = Host::new("budget-left-out");
    let prefix = format!("left-out-{}-avd", std::process::id());
    let _others = another_run_s_emulators(&host, &prefix);
    let serials = serials_of(&prefix);
    assert_eq!(serials.len(), usize::from(OTHERS), "{serials:?}");
    let avd_home = host.dir.path().join("avd");

    let out = host.run(&["sim", "budget", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim budget --json");
    assert_eq!(said["avdHomeOnly"], true, "{said}");
    assert_eq!(said["avdHome"], avd_home.display().to_string(), "{said}");
    let left = not_counted_of(&said, &prefix);
    assert_eq!(
        left.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
        serials,
        "{said}"
    );
    assert!(
        left.iter()
            .all(|(s, avd)| s.starts_with("emulator-") && avd.starts_with(&prefix))
    );

    let out = host.run(&["sim", "budget"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let printed = String::from_utf8_lossy(&out.stdout);
    let line = printed
        .lines()
        .find(|l| l.starts_with("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1: "))
        .unwrap_or_else(|| panic!("no line says the variable is in effect: {printed}"));
    assert!(line.contains(&avd_home.display().to_string()), "{line}");
    for serial in &serials {
        assert!(line.contains(&format!("{serial} ({prefix}-")), "{line}");
    }
}

/// `--device` asks for room for one device and says the same: which AVD
/// home was counted and which running emulators were not.
#[test]
fn sim_budget_for_one_device_names_the_emulators_another_avd_home_runs() {
    let host = Host::new("budget-device-left-out");
    let prefix = format!("device-left-out-{}-avd", std::process::id());
    let _others = another_run_s_emulators(&host, &prefix);
    let serials = serials_of(&prefix);
    assert_eq!(serials.len(), usize::from(OTHERS), "{serials:?}");
    let avd_home = host.dir.path().join("avd");
    let device = "emulator-5998";

    let out = host.run(&["sim", "budget", "--device", device, "--json"]);
    let said = object(&out, "sim budget --device --json");
    assert_eq!(said["avdHomeOnly"], true, "{said}");
    assert_eq!(said["avdHome"], avd_home.display().to_string(), "{said}");
    let left: Vec<String> = not_counted_of(&said, &prefix)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    assert_eq!(left, serials, "{said}");

    let out = host.run(&["sim", "budget", "--device", device]);
    let printed = String::from_utf8_lossy(&out.stdout);
    let line = printed
        .lines()
        .find(|l| l.starts_with("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1: "))
        .unwrap_or_else(|| panic!("no line says the variable is in effect: {}", text(&out)));
    assert!(line.contains(&avd_home.display().to_string()), "{line}");
    for serial in &serials {
        assert!(line.contains(&format!("{serial} ({prefix}-")), "{line}");
    }
}

#[test]
fn sim_budget_with_every_emulator_counted_leaves_none_out() {
    let host = Host::new("budget-all-counted");
    let prefix = format!("all-counted-{}-avd", std::process::id());
    let _others = another_run_s_emulators(&host, &prefix);
    let out = host
        .command(&["sim", "budget", "--json"])
        .env("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY", "0")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim budget --json");
    assert_eq!(said["avdHomeOnly"], false, "{said}");
    assert_eq!(said["avdHome"], Value::Null, "{said}");
    assert_eq!(said["notCounted"], serde_json::json!([]), "{said}");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(
        !printed.contains("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1"),
        "{printed}"
    );
}

#[test]
fn the_cli_guide_names_each_field_sim_budget_prints() {
    let host = Host::new("budget-fields");
    let out = host.run(&["sim", "budget", "--json"]);
    let said = object(&out, "sim budget --json");
    let guide = include_str!("../../../../docs/ai-guide/05-cli.md");
    let sentence = guide
        .split("`sim budget` prints")
        .nth(1)
        .expect("the guide says what `sim budget` prints")
        .split("`record status`")
        .next()
        .expect("a first part");
    let mut named = Vec::new();
    for key in said.as_object().expect("an object").keys() {
        if key != "ok" {
            assert!(
                sentence.contains(&format!("`{key}`")),
                "05-cli.md does not say `sim budget` prints `{key}`: {sentence}"
            );
            named.push(key.as_str());
        }
    }
    named.sort_unstable();
    assert_eq!(
        named,
        ["avdHome", "avdHomeOnly", "notCounted", "room", "short"],
        "{said}"
    );
}

//! Four commands whose read-back reads again, each run against a device
//! that still shows the old state at the first look after the change and
//! the asked state at the second.
//!
//! The sentence `after looking for 3 s` is put together apart from the
//! looking, so a command that looked once still said it: only the count
//! of looks the device received, and the time the command took, tell the
//! two apart.

use super::a_device_change_is_read_back::{APP, Host, done, listed, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_read_back_looks_until_the_bound::{changing_after, count, took_the_bound};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok};
use super::every_command_answers_in_json::EMULATOR;
use super::host_state_is_read_back::a_process_that_has_ended;
use super::plain_runner::runner;
use serde_json::{Value, json as value};
use smix_adb::accessibility::TALKBACK;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::time::{Duration, Instant};

/// The calls after the first one that has `act` in it which have `read`.
fn looks_after(asked: &[String], act: &str, read: &str) -> usize {
    let acted = asked
        .iter()
        .position(|l| l.contains(act))
        .unwrap_or_else(|| panic!("`{act}` was never asked: {asked:?}"));
    count(&asked[acted..], read)
}

/// The arms of an emulator whose settings read `old` until a setting is
/// put and for `looks_old` reads after that, and `new` from then on.
fn emulator_settings(host: &Host, looks_old: u32, old: &str, new: &str) -> String {
    let put = host.at("put");
    let later = changing_after(
        &host.at("looks"),
        looks_old,
        &format!("echo '{old}'"),
        &format!("echo '{new}'"),
    );
    format!(
        "*settings\\ put*) touch '{put}'; exit 0;;\n\
         *settings\\ list*) echo 'secure.enabled_accessibility_services={TALKBACK}'; \
         if [ -e '{put}' ]; then {later}; else echo '{old}'; fi; exit 0;;\n\
         *emu\\ network\\ status*) echo 'Current network status:'; \
         echo '  download speed:      0 bits/s (0.0 KB/s)'; \
         echo '  upload speed:        0 bits/s (0.0 KB/s)'; \
         echo '  minimum latency:  0 ms'; echo '  maximum latency:  0 ms'; exit 0;;\n\
         {}",
        listed()
    )
}

/// The one result `smix <args> --json` printed, having exited 0, and how
/// long the command took.
fn changed(host: &Host, args: &[&str]) -> (Value, Duration) {
    let mut line = args.to_vec();
    line.push("--json");
    let began = Instant::now();
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let took = began.elapsed();
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    (said, took)
}

const TEXT_SIZE: [&str; 5] = ["sim", "settings", "--device", EMULATOR, "text-size=1.3"];

#[test]
fn a_setting_that_reads_the_old_value_at_the_first_look_is_read_again() {
    let host = Host::new("setting-arriving");
    host.adb(&emulator_settings(
        &host,
        1,
        "system.font_scale=1.0",
        "system.font_scale=1.3",
    ));
    let (said, _) = changed(&host, &TEXT_SIZE);
    read_back(&said, Ok(()));
    let asked = host.asked();
    assert_eq!(
        looks_after(&asked, "settings put system font_scale", "settings list"),
        2,
        "reads of the settings after the change: {asked:?}"
    );
}

#[test]
fn a_setting_that_never_reads_as_asked_is_said_with_how_long_it_was_looked_for() {
    let host = Host::new("setting-staying");
    host.adb(&emulator_settings(
        &host,
        u32::MAX,
        "system.font_scale=1.0",
        "system.font_scale=1.3",
    ));
    let (said, took) = changed(&host, &TEXT_SIZE);
    read_back(&said, Err("text-size was set to 1.3 and reads"));
    read_back(&said, Err("after looking for 3 s"));
    took_the_bound(&said, took);
    assert!(
        took >= Duration::from_secs(3),
        "it returned after {took:?}: {said}"
    );
    let asked = host.asked();
    assert!(
        looks_after(&asked, "settings put system font_scale", "settings list") > 1,
        "the settings were read once after the change: {asked:?}"
    );
}

/// A device that rounds what it is given reads neither the old value nor
/// the one asked, and goes on reading so: the second look is the answer.
#[test]
fn a_setting_that_came_to_rest_on_another_value_is_said_at_the_second_look() {
    let host = Host::new("setting-resting");
    host.adb(&emulator_settings(
        &host,
        0,
        "system.font_scale=1.0",
        "system.font_scale=1.15",
    ));
    let (said, took) = changed(&host, &TEXT_SIZE);
    let asked = host.asked();
    assert_eq!(
        looks_after(&asked, "settings put system font_scale", "settings list"),
        2,
        "reads of the settings after the change: {asked:?}"
    );
    assert!(
        took < Duration::from_secs(2),
        "it returned after {took:?}: {said}"
    );
    read_back(
        &said,
        Err("text-size was set to 1.3 and reads 1.15, and read the same at two looks in a row"),
    );
    let why = said["why"].as_str().expect("a reason");
    assert!(!why.contains("after looking for"), "{said}");
}

/// The switch reads as set at once; the app on the device, asked through
/// the runner recorded for it, reads the screen reader a look later.
#[test]
fn an_app_that_reads_a_switch_a_moment_later_is_asked_again() {
    let host = Host::new("accessibility-arriving");
    host.adb(&emulator_settings(
        &host,
        0,
        "secure.font_weight_adjustment=0",
        "secure.font_weight_adjustment=300",
    ));
    let app_reads = |on: bool| ("/accessibility", json(value!({ "touchExploration": on })));
    let (port, asked) = runner(&[app_reads(false), app_reads(true)], ok());
    // the runner's process is this one, so its record stands; the device's
    // last holder has ended, so the command may take the device
    let leases = LeaseDir::at(host.machine.join("leases"));
    let runner_up = Resource::AndroidRunner {
        port,
        serial: EMULATOR.into(),
        proc: smix_lease::store::identify_self(),
        bundle: None,
    };
    smix_lease::store::add_resource(&leases, EMULATOR, runner_up).expect("record a runner");
    smix_lease::store::set_holder(&leases, EMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    let (said, _) = changed(
        &host,
        &[
            "sim",
            "accessibility",
            "--device",
            EMULATOR,
            "--bold-text",
            "on",
        ],
    );
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["boldText"], true, "{said}");
    assert_eq!(said["after"]["app"]["touchExploration"], true, "{said}");
    let asked = asked.methods();
    assert_eq!(
        asked.iter().filter(|a| *a == "GET /accessibility").count(),
        2,
        "what the app reads was asked for: {asked:?}"
    );
}

/// What `/coordinate-space` answers on a device turned to `orientation`.
fn turned(orientation: &str) -> (&'static str, super::plain_runner::Answer) {
    let frame = value!({ "x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0 });
    (
        "/coordinate-space",
        json(value!({
            "appFrame": frame, "snapshotRootFrame": frame,
            "deviceOrientation": orientation, "eventRecordOrientation": orientation,
            "spacesAgree": true,
        })),
    )
}

/// `smix sim orientation portrait` on a simulator that does not fold, whose
/// runner answers `/coordinate-space` with `reads` in that order and the
/// last of them from then on: what it printed, how long it took, and the
/// reads of the orientation it made after the turn.
fn turned_to_portrait(name: &str, reads: &[&str]) -> (Value, Duration, usize) {
    let host = Host::new(name);
    // one screen: a simulator that does not fold takes the runner's turn
    host.xcrun(&format!(
        "devicectl*displays*) \
         echo '{{\"result\":{{\"displays\":[{{\"displayId\":1,\"primary\":true}}]}}}}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let mut paths = vec![("/set-orientation", ok())];
    paths.extend(reads.iter().map(|read| turned(read)));
    let (port, asked) = runner(&paths, ok());
    let port = port.to_string();
    let (said, took) = changed(
        &host,
        &[
            "sim",
            "orientation",
            "portrait",
            "--device",
            SIMULATOR,
            "--runner-port",
            &port,
        ],
    );
    let asked = asked.methods();
    let looks = looks_after(&asked, "POST /set-orientation", "GET /coordinate-space");
    (said, took, looks)
}

/// How long an orientation is read at every look before it is the answer.
const STAYS: Duration = smix_sdk::looked::STAYS;

#[test]
fn a_simulator_still_turned_the_old_way_at_the_first_look_is_read_again() {
    let (said, took, looks) =
        turned_to_portrait("orientation-arriving", &["landscapeLeft", "portrait"]);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["orientation"], "portrait", "{said}");
    assert!(took >= STAYS, "it returned after {took:?}: {said}");
    // one look the old way, then looks a rest apart until the span has passed
    assert!((3..=7).contains(&looks), "{looks} reads of the orientation");
}

#[test]
fn a_simulator_that_reads_as_asked_at_every_look_is_verified_after_the_span() {
    let (said, took, looks) = turned_to_portrait("orientation-staying", &["portrait"]);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["orientation"], "portrait", "{said}");
    assert!(took >= STAYS, "it returned after {took:?}: {said}");
    assert!((2..=6).contains(&looks), "{looks} reads of the orientation");
}

/// The device reads the way asked while it is still turning and comes to
/// rest the other way: the first look is not the answer.
#[test]
fn a_simulator_that_reads_as_asked_once_and_then_otherwise_is_not_verified() {
    let (said, took, looks) =
        turned_to_portrait("orientation-bouncing", &["portrait", "landscapeLeft"]);
    read_back(
        &said,
        Err("the runner read the device as portrait and it did not stay so for 0.5 s on end"),
    );
    read_back(&said, Err("it now reads the device as landscapeRight"));
    assert_eq!(said["after"]["orientation"], "landscapeRight", "{said}");
    assert!(
        took >= smix_sdk::looked::BOUND,
        "it returned after {took:?}: {said}"
    );
    assert!(looks > 2, "{looks} reads of the orientation");
}

#[test]
fn an_app_with_no_process_at_the_first_look_after_its_launch_is_read_again() {
    let host = Host::new("sim-launch-arriving");
    let job = format!("UIKitApplication:{APP}[ab12][rb-legacy]");
    let row = |pid: &str| format!("printf '%s\\t0\\t%s\\n' {pid} '{job}'; exit 0");
    let launched = host.at("launched");
    let later = changing_after(&host.at("looks"), 1, &row("-"), &row("4242"));
    host.xcrun(&format!(
        "simctl\\ launch*) touch '{launched}'; echo '{APP}: 4242'; exit 0;;\n\
         simctl\\ spawn*launchctl\\ list*) \
         if [ -e '{launched}' ]; then {later}; else {}; fi;;\n{}",
        row("-"),
        simulator(&host)
    ));
    let began = std::time::Instant::now();
    let said = done(
        &host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    );
    super::a_value_read_once_and_lost_is_not_verified::held_since(began, &said);
    read_back(&said, Ok(()));
    let asked = host.asked_xcrun();
    // read until the process has stayed listed: one look before it is, then the span's looks
    let looks = looks_after(&asked, "simctl launch", "launchctl list");
    assert!((3..=7).contains(&looks), "{looks} reads: {asked:?}");
}

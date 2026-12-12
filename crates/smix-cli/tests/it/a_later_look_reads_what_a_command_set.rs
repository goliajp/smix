//! Three commands whose read-back reads again, each run against a device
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
pub(super) fn looks_after(asked: &[String], act: &str, read: &str) -> usize {
    let acted = asked
        .iter()
        .position(|l| l.contains(act))
        .unwrap_or_else(|| panic!("`{act}` was never asked: {asked:?}"));
    count(&asked[acted..], read)
}

/// The arms of an emulator whose settings read `old` until a setting is
/// put and for `looks_old` reads after that, and `new` from then on.
pub(super) fn emulator_settings(host: &Host, looks_old: u32, old: &str, new: &str) -> String {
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
pub(super) fn changed(host: &Host, args: &[&str]) -> (Value, Duration) {
    changed_with(host, args, &[])
}

/// [`changed`], with `env` set for the command.
fn changed_with(host: &Host, args: &[&str], env: &[(&str, &str)]) -> (Value, Duration) {
    let mut line = args.to_vec();
    line.push("--json");
    let began = Instant::now();
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .envs(env.iter().copied())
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

/// Write down in the host's machine directory that `runner` is up for
/// `device`. The runner's process is this one, so its record stands; the
/// device's last holder has ended, so the command may take the device.
fn recorded(host: &Host, device: &str, runner: Resource) {
    let leases = LeaseDir::at(host.machine.join("leases"));
    smix_lease::store::add_resource(&leases, device, runner).expect("record a runner");
    smix_lease::store::set_holder(&leases, device, a_process_that_has_ended())
        .expect("name its holder");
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
    let runner_up = Resource::AndroidRunner {
        port,
        serial: EMULATOR.into(),
        proc: smix_lease::store::identify_self(),
        bundle: None,
    };
    recorded(&host, EMULATOR, runner_up);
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

/// Connected through CoreSimulator, a keyboard the runner reports a look
/// later. A debug build takes the stand-in the variable names in place of
/// CoreSimulator, so this runs on a machine without one.
#[cfg(debug_assertions)]
#[test]
fn a_keyboard_the_device_reports_a_look_after_it_was_connected_is_read_again() {
    let host = Host::new("keyboard-arriving");
    host.xcrun(&simulator(&host));
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    let reports = |keyboard: &str| {
        let state = value!({
            "hardwareKeyboard": keyboard, "device": "simulator", "udid": SIMULATOR,
            "focused": null, "focusRead": false,
        });
        ("/keyboard-state", json(state))
    };
    // the read before the change, then the first look after it, report none
    let none = reports("disconnected");
    let (port, asked) = runner(&[none.clone(), none, reports("connected")], ok());
    let proc = smix_lease::store::identify_self();
    let (bundle, log) = (None, None);
    recorded(
        &host,
        SIMULATOR,
        Resource::Runner {
            port,
            proc,
            bundle,
            log,
        },
    );
    let switched = host.at("switched");
    let (said, _) = changed_with(
        &host,
        &[
            "sim",
            "settings",
            "--device",
            SIMULATOR,
            "hardware-keyboard=on",
        ],
        &[("SMIX_HARDWARE_KEYBOARD_STAND_IN", &switched)],
    );
    let written = std::fs::read_to_string(&switched).expect("the stand-in was written");
    assert_eq!(written, format!("{SIMULATOR} on\n"));
    let asked = asked.methods();
    assert_eq!(
        asked.iter().filter(|a| *a == "GET /keyboard-state").count(),
        3,
        "one read before the change and two after it: {asked:?}"
    );
    read_back(&said, Ok(()));
    assert_eq!(
        said["after"]["settings"]["hardware-keyboard"], true,
        "{said}"
    );
}

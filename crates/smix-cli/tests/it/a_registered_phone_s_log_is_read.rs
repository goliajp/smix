//! `sim log` reads a registered physical Android device's logcat, refuses
//! a physical iPhone or iPad in the platform table's words, and refuses an
//! unregistered phone the way `sim resolve` does.
//!
//! The guard that runs before a device is resolved took any unregistered
//! name that is not an emulator serial for a simulator, so a phone's
//! serial was refused as "an iOS Simulator"; and a registered Android
//! phone, which adb reads like an emulator, was refused outright. Every
//! device here is made up, every adb call reaches a stand-in that writes
//! down its arguments, and the adb server asked is one nobody listens on.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::an_act_refused_prints_the_failure_shape::FAILURE_KEYS;
use super::every_command_answers_in_json::EMULATOR;
use smix_sdk::device_control::{Availability, command_availability};
use smix_simctl::registry::DeviceKind;
use std::process::Output;

const PHONE: &str = "R5CX00FAKE02";
const UNREGISTERED: &str = "R5CX00FAKE01";
const IPHONE: &str = "00000000-00000000005A1E01";
const APP: &str = "com.example.logged";

/// A host whose adb lists the emulator and both made-up phones, prints two
/// log lines and knows one package, with the Android phone and the iPhone
/// registered.
fn host(tag: &str) -> Host {
    let host = Host::with_adb(
        tag,
        &format!(
            "devices*) echo 'List of devices attached'; \
             printf '{EMULATOR}\\tdevice\\n{PHONE}\\tdevice\\n{UNREGISTERED}\\tdevice\\n'; exit 0;;\n\
             *logcat*) echo 'I/one: the first line'; echo 'W/two: the second line'; exit 0;;\n\
             *'pm list packages'*) echo 'package:{APP} uid:10123'; exit 0;;"
        ),
    );
    for (alias, id, kind) in [
        ("made-up-android", PHONE, "physical-android"),
        ("made-up-iphone", IPHONE, "physical-ios"),
    ] {
        let out = host.run(&["sim", "register", alias, "--device", id, "--kind", kind]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "register {alias}: {}",
            text(&out)
        );
    }
    host
}

/// What adb was asked while `args` ran, and what smix printed.
fn asked_during(host: &Host, args: &[&str]) -> (Output, Vec<String>) {
    let before = host.asked().len();
    let out = host.run(args);
    (out, host.asked().split_off(before))
}

fn logcat_calls(calls: &[String]) -> Vec<&String> {
    calls.iter().filter(|c| c.contains("logcat")).collect()
}

/// The serial that follows `-s` in one adb call.
fn serial_of(call: &str) -> Option<&str> {
    let mut words = call.split_whitespace();
    words.by_ref().find(|w| *w == "-s")?;
    words.next()
}

#[test]
fn a_registered_android_phone_s_log_is_printed_line_by_line() {
    let host = host("phone-log-read");
    let line = ["sim", "log", "--device", "made-up-android", "--json"];
    let (out, calls) = asked_during(&host, &line);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let printed: Vec<serde_json::Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?} is not JSON: {e}")))
        .collect();
    let (last, lines) = printed.split_last().expect("smix printed something");
    assert_eq!(
        *last,
        serde_json::json!({ "ok": true, "verb": "sim log" }),
        "{}",
        text(&out)
    );
    let said: Vec<&str> = lines
        .iter()
        .map(|l| l["line"].as_str().unwrap_or("<none>"))
        .collect();
    assert_eq!(said, ["I/one: the first line", "W/two: the second line"]);
    for l in lines {
        assert_eq!(l.as_object().map(|o| o.len()), Some(1), "{l}");
    }
    let logcat = logcat_calls(&calls);
    assert_eq!(logcat.len(), 1, "adb was asked: {calls:?}");
    assert_eq!(
        serial_of(logcat[0]),
        Some(PHONE),
        "adb was asked: {calls:?}"
    );
}

#[test]
fn without_json_the_log_is_printed_as_adb_prints_it() {
    let host = host("phone-log-plain");
    let out = host.run(&["sim", "log", "--device", "made-up-android"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "I/one: the first line\nW/two: the second line\n"
    );
}

#[test]
fn an_unregistered_phone_is_refused_as_sim_resolve_refuses_it() {
    let host = host("phone-log-unregistered");
    let (log, calls) = asked_during(&host, &["sim", "log", "--device", UNREGISTERED, "--json"]);
    let resolve = host.run(&["sim", "resolve", "--device", UNREGISTERED, "--json"]);
    assert_eq!(resolve.status.code(), Some(1), "{}", text(&resolve));
    assert_eq!(log.status.code(), resolve.status.code(), "{}", text(&log));
    let (log, resolve) = (object(&log, "sim log"), object(&resolve, "sim resolve"));
    assert_eq!(log["cause"], "flow", "{log}");
    assert_eq!(log["cause"], resolve["cause"], "{log}\n{resolve}");
    let message = log["message"].as_str().expect("a failure has a message");
    assert_eq!(
        Some(message),
        resolve["message"].as_str(),
        "{log}\n{resolve}"
    );
    assert!(message.contains(UNREGISTERED), "{message}");
    assert!(
        !message.contains("iOS Simulator"),
        "a phone called a simulator: {message}"
    );
    assert!(logcat_calls(&calls).is_empty(), "adb was asked: {calls:?}");
}

#[test]
fn a_physical_iphone_is_refused_in_the_table_s_words() {
    let Some(Availability::RefusedByName { why, instead, .. }) =
        command_availability("app_log", DeviceKind::PhysicalIos)
    else {
        panic!("the table does not refuse a physical iPhone's log by name");
    };
    let host = host("phone-log-iphone");
    let (out, calls) = asked_during(
        &host,
        &["sim", "log", "--device", "made-up-iphone", "--json"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "sim log on an iPhone");
    for key in FAILURE_KEYS {
        assert!(said.get(key).is_some(), "no `{key}`: {said}");
    }
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "flow", "{said}");
    assert_eq!(
        said["message"],
        format!("made-up-iphone cannot do this: {why}\nInstead: {instead}"),
        "{said}"
    );
    assert!(calls.is_empty(), "adb was asked: {calls:?}");
}

#[test]
fn a_phone_s_log_is_asked_of_adb_as_an_emulator_s_is() {
    let host = host("phone-log-same-calls");
    let mut compared = 0;
    for extra in [
        &["--app", APP][..],
        &["--follow", "--timeout-ms", "500"][..],
    ] {
        let on = |device: &str| {
            let mut line = vec!["sim", "log", "--device", device, "--json"];
            line.extend_from_slice(extra);
            let (out, calls) = asked_during(&host, &line);
            assert_eq!(out.status.code(), Some(0), "{line:?}: {}", text(&out));
            // whether adb starts is asked once and remembered on this
            // machine, by whichever command comes first
            calls
                .into_iter()
                .filter(|c| c != "version")
                .collect::<Vec<_>>()
        };
        let emulator = on(EMULATOR);
        let phone: Vec<String> = on("made-up-android")
            .iter()
            .map(|c| c.replace(PHONE, EMULATOR))
            .collect();
        assert!(
            !logcat_calls(&emulator).is_empty(),
            "{extra:?}: {emulator:?}"
        );
        assert_eq!(phone, emulator, "{extra:?}");
        compared += 1;
    }
    assert_eq!(compared, 2);
}

/// The doc's table of where `sim log` works says what the platform table
/// says.
#[test]
fn the_guide_says_where_a_log_is_read_as_the_table_does() {
    let guide = include_str!("../../../../docs/ai-guide/05-cli.md");
    let rows: Vec<(String, String)> = guide
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "| Device | `sim log` |")
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            (cells[0].to_string(), cells[1].to_string())
        })
        .collect();
    assert_eq!(rows.len(), 4, "the guide's `sim log` table: {rows:?}");
    let named = |kind| match kind {
        DeviceKind::Simulator => "iOS Simulator",
        DeviceKind::Emulator => "Android emulator",
        DeviceKind::PhysicalIos => "physical iPhone or iPad",
        DeviceKind::PhysicalAndroid => "registered physical Android device",
    };
    for (kind, (device, cell)) in DeviceKind::ALL.iter().zip(&rows) {
        assert_eq!(device, named(*kind), "{rows:?}");
        let word = match command_availability("app_log", *kind) {
            Some(Availability::Works) => "reads",
            Some(Availability::RefusedByName { .. }) => "refused",
            None => "<no row>",
        };
        assert_eq!(cell, word, "{kind:?}: {rows:?}");
    }
}

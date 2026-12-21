//! A command that asks a runner only when this machine records one for
//! the device finishes without it.
//!
//! Exit 6 is for a command whose work is a request to a runner. These do
//! their own job through `adb` or `simctl` and ask a recorded runner for
//! one more reading; with the runner recorded and not answering,
//! `sim accessibility` exited 6 on a read that had finished, and
//! `sim notification list` printed no list at all. Each now exits by its
//! own outcome and says, in one field and one sentence form, which port
//! did not answer and what was not read. Every ledger here is written into
//! a machine directory of the test's own, with made-up identifiers.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_failure_says_whose_it_is::emulator_with_a_notification;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::{EMULATOR, executable};
use super::nobody_listens::{NobodyListens, nobody_listens};
use serde_json::{Value, json};

/// The one sentence form: the port, that the runner did not answer, and
/// what was not read.
pub(super) fn sentence(port: &NobodyListens, what: &str) -> String {
    let port = port.port();
    format!("the runner recorded on port {port} could not be reached, so {what} was not read")
}

/// Write down, in the host's own machine directory, that a runner this
/// test process stands for is up for `device` on a port nothing listens on.
fn recorded(host: &Host, device: &str, resource: &str) -> NobodyListens {
    let port = nobody_listens();
    recorded_on(host, device, resource, port.port());
    port
}

/// The same record, for a runner on `port`.
pub(super) fn recorded_on(host: &Host, device: &str, resource: &str, port: u16) {
    let me = serde_json::to_value(smix_lease::store::identify_self()).expect("an identity");
    let ledger = json!({
        "deviceId": device,
        "holder": me,
        "acquiredAt": "2020-01-01T00:00:00+00:00",
        "heartbeatAt": "2020-01-01T00:00:00+00:00",
        "resources": [
            { "kind": resource, "port": port, "serial": device, "proc": me },
        ],
    });
    let leases = host.machine.join("leases");
    std::fs::create_dir_all(&leases).expect("the machine dir is writable");
    std::fs::write(leases.join(format!("{device}.json")), ledger.to_string())
        .expect("the machine dir is writable");
}

fn run(host: &Host, line: &[&str]) -> std::process::Output {
    host.command(line)
        .env("ANDROID_ADB_SERVER_PORT", nobody_listens())
        .output()
        .expect("smix runs")
}

/// What `smix <line> --json` printed, having exited 0.
pub(super) fn finished(host: &Host, line: &[&str]) -> Value {
    let mut line = line.to_vec();
    line.push("--json");
    let out = run(host, &line);
    let what = format!("smix {}", line.join(" "));
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` finished its own job without the runner and did not exit 0: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    said
}

/// An emulator with a recorded runner that does not answer, and its port.
fn emulator(tag: &str) -> (Host, NobodyListens) {
    let host = Host::new(tag);
    host.adb(&emulator_with_a_notification(&host));
    let port = recorded(&host, EMULATOR, "androidRunner");
    (host, port)
}

/// A simulator with a recorded runner that does not answer, and its port.
fn a_simulator(tag: &str) -> (Host, NobodyListens) {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    // shut down, its settings are read from its preferences file, where
    // `plutil` finds neither a language nor a region set
    executable(&host.dir.path().join("bin/plutil"), "#!/bin/sh\nexit 1\n");
    let preferences = host
        .machine
        .join("Library/Developer/CoreSimulator/Devices")
        .join(SIMULATOR)
        .join("data/Library/Preferences");
    std::fs::create_dir_all(&preferences).expect("the machine dir is writable");
    std::fs::write(preferences.join(".GlobalPreferences.plist"), "").expect("writable");
    let port = recorded(&host, SIMULATOR, "runner");
    (host, port)
}

const ACCESSIBILITY: [&str; 4] = ["sim", "accessibility", "--device", SIMULATOR];
const SETTINGS: [&str; 4] = ["sim", "settings", "--device", SIMULATOR];
const LIST: [&str; 7] = [
    "sim",
    "notification",
    "list",
    "--device",
    EMULATOR,
    "--app",
    APP,
];

#[test]
fn reading_accessibility_finishes_and_says_what_an_app_reads_was_not_read() {
    let (host, port) = a_simulator("unanswered-accessibility");
    let said = finished(&host, &ACCESSIBILITY);
    assert!(said["app"].is_null(), "{said}");
    assert_eq!(
        said["notRead"],
        json!({ "app": sentence(&port, "what an app reads") }),
        "{said}"
    );
}

#[test]
fn reading_settings_finishes_and_says_the_hardware_keyboard_was_not_read() {
    let (host, port) = a_simulator("unanswered-settings");
    let said = finished(&host, &SETTINGS);
    // not set on through smix: off by this machine's record, the device unasked
    assert_eq!(said["settings"]["hardware-keyboard"], false, "{said}");
    assert_eq!(
        said["notRead"],
        json!({ "hardware-keyboard": sentence(&port, "whether a hardware keyboard is connected") }),
        "{said}"
    );
}

#[test]
fn listing_notifications_prints_the_list_and_says_the_screen_was_not_read() {
    let (host, port) = emulator("unanswered-list");
    let said = finished(&host, &LIST);
    let listed = said["notifications"].as_array().expect("a list");
    assert_eq!(listed.len(), 1, "{said}");
    assert_eq!(listed[0]["title"], "Order", "{said}");
    assert!(listed[0]["where"].is_null(), "{said}");
    assert_eq!(
        said["notRead"],
        json!({ "where": sentence(&port, "where each notification shows on the screen") }),
        "{said}"
    );
}

/// With a runner that answers, or none recorded, nothing is left unread.
#[test]
fn a_list_with_no_runner_recorded_leaves_nothing_unread() {
    let host = Host::new("no-runner-recorded-list");
    host.adb(&emulator_with_a_notification(&host));
    let said = finished(&host, &LIST);
    assert_eq!(said["notRead"], json!({}), "{said}");
}

#[test]
fn the_text_of_each_carries_the_same_sentence() {
    let (android, port) = emulator("unanswered-text");
    let (ios, ios_port) = a_simulator("unanswered-text-ios");
    let mut read = 0;
    for (host, line, want) in [
        (
            &ios,
            &ACCESSIBILITY[..],
            sentence(&ios_port, "what an app reads"),
        ),
        (
            &ios,
            &SETTINGS[..],
            sentence(&ios_port, "whether a hardware keyboard is connected"),
        ),
        (
            &android,
            &LIST[..],
            sentence(&port, "where each notification shows on the screen"),
        ),
    ] {
        let out = run(host, line);
        assert_eq!(out.status.code(), Some(0), "{line:?}: {}", text(&out));
        assert!(
            String::from_utf8_lossy(&out.stdout).contains(&want),
            "{line:?} does not say {want:?}: {}",
            text(&out)
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// `sim launch` on Android reads the app's window through a recorded
/// runner: with it not answering the app was still started.
#[test]
fn a_launch_on_android_is_unverified_with_the_same_sentence() {
    let host = Host::new("unanswered-launch");
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'LaunchState: COLD'; \
         echo 'Activity: {APP}/.Main'; echo 'TotalTime: 100'; echo 'WaitTime: 120'; \
         echo 'Complete'; exit 0;;\n{}\n{}",
        super::a_device_change_is_read_back::USERS,
        emulator_with_a_notification(&host)
    ));
    let port = recorded(&host, EMULATOR, "androidRunner");
    let said = finished(
        &host,
        &["sim", "launch", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(said["verb"], "sim launch", "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], sentence(&port, "its window list"), "{said}");
    // a look that failed ended the read, which says how long it took
    assert!(said["lookedMs"].is_u64(), "{said}");
}

/// `sim launch` on a simulator asks XCUITest through a recorded runner:
/// with it not answering the app was still started, and why says so in
/// the same sentence.
#[test]
fn a_launch_on_a_simulator_is_unverified_with_the_same_sentence() {
    let host = Host::new("unanswered-sim-launch");
    host.xcrun(&format!(
        "simctl\\ launch*) echo '{APP}: 4242'; exit 0;;\n\
         simctl\\ spawn*launchctl\\ list*) echo '4242 0 UIKitApplication:{APP}[test]'; exit 0;;\n{}",
        simulator(&host)
    ));
    let port = recorded(&host, SIMULATOR, "runner");
    let said = finished(
        &host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    );
    assert_eq!(said["verb"], "sim launch", "{said}");
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    let sentence = sentence(&port, "whether XCUITest sees the app in front");
    assert!(why.contains(&sentence), "{said}");
}

/// A recorded runner that answers with an error is not one that did not
/// answer: the read failed, and with `--json` the failure is the only
/// object printed, with whose failure it is.
#[test]
fn a_read_whose_runner_answered_an_error_prints_one_failure() {
    use std::io::{Read, Write};
    let (host, _) = a_simulator("refusing-accessibility");
    let port = super::plain_runner::stand_in::serving(|incoming| {
        for mut stream in incoming {
            let mut asked = [0u8; 2048];
            let _ = stream.read(&mut asked);
            let body = r#"{"error":"no_app","message":"nothing to ask"}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    recorded_on(&host, SIMULATOR, "runner", port);
    let mut line = ACCESSIBILITY.to_vec();
    line.push("--json");
    let out = run(&host, &line);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix sim accessibility --json");
    assert_eq!(said["ok"], false, "{said}");
    assert!(said["cause"].is_string(), "{said}");
    let message = said["message"].as_str().expect("a sentence");
    assert!(message.contains("answered with an error"), "{said}");
}

/// A recorded runner that takes the read and never answers is neither one
/// that did not answer nor one that answered with an error: this side
/// stopped waiting, every try a read is allowed, and the failure is the
/// machine's, as every other surface says of the same error.
#[test]
#[ignore = "waits out every try of the read at the route's full wait: about 153 s"]
fn a_read_whose_runner_never_answers_is_the_host_s_failure() {
    use super::an_act_is_read_back::{json, ok};
    use super::plain_runner::runner;
    let (host, _) = a_simulator("silent-accessibility");
    let never = json(json!({})).held_for(std::time::Duration::from_secs(3600));
    let (port, asked) = runner(&[("/accessibility", never)], ok());
    recorded_on(&host, SIMULATOR, "runner", port);
    let mut line = ACCESSIBILITY.to_vec();
    line.push("--json");
    let out = run(&host, &line);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix sim accessibility --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let reads = asked.methods();
    let reads = reads.iter().filter(|a| *a == "GET /accessibility").count();
    // one read, sent every try a read is allowed
    assert_eq!(reads, 3, "{said}");
    let tries = u32::try_from(reads).expect("a few tries");
    let each = smix_runner_client::route_limits::route_wait("/accessibility", false)
        .expect("the route's wait is fixed");
    let secs = |d: std::time::Duration| d.as_secs_f64();
    assert_eq!(
        said["message"],
        format!(
            "{SIMULATOR}: the runner on port {port} took the /accessibility request and did not \
             answer within {} s ({tries} tries of {} s), so what an app reads was not checked; {}",
            secs(each * tries),
            secs(each),
            smix_runner_client::NO_ANSWER_NEXT
        ),
        "{said}"
    );
}

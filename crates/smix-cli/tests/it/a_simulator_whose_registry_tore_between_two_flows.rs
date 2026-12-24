//! A simulator or an emulator is driven whatever the registry says, once
//! simctl's list or its serial shows what it is. When simctl had to be asked
//! and did not answer, the flow stops before anything is sent to the device,
//! for the machine, and says it was simctl.
//!
//! Each change happens between the two flows of one command: the stand-in
//! tool makes it at the first flow's wipe.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_phone_whose_registry_tore_between_two_flows::book;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{LIST_FAILS, SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok};
use super::an_opt_in_taken_back_between_two_flows::recorded;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::runner;
use serde_json::{Value, json as value};
use std::process::Output;

/// Shell that writes the registry over so that it does not open.
fn tear(host: &Host) -> String {
    let book = book(host);
    format!(
        "rm -rf '{kv}'; printf '%s' '{{ not json' > '{sims}'",
        kv = book.join("kv").display(),
        sims = book.join("sims.json").display()
    )
}

/// The registry is still one that does not open: reading it brings back
/// its store and leaves the file that was written over.
fn still_torn(host: &Host, out: &Output) {
    let sims = std::fs::read_to_string(book(host).join("sims.json"));
    assert_eq!(sims.ok().as_deref(), Some("{ not json"), "{}", text(out));
}

/// An arm that does `then` the first time `call` is asked, and ends 0.
fn the_first_time(host: &Host, call: &str, then: &str) -> String {
    let done = host.at(&format!("{}.done", call.replace(['\\', ' ', '*'], "")));
    format!("{call}) if [ ! -e '{done}' ]; then touch '{done}'; {then}; fi; exit 0;;")
}

/// A runner that answers whatever a run asks.
pub(super) fn a_runner() -> u16 {
    let health = json(value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") }));
    let session = json(value!({ "sessionId": "S1", "activatedOnce": true }));
    let (port, _asked) = runner(&[("/health", health), ("/session/open", session)], ok());
    port
}

/// Every JSON object on stdout, one for each flow.
pub(super) fn answers(out: &Output) -> Vec<Value> {
    serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}: {}", text(out)))
}

/// Two flows that clear the app on `device`: the second one's answer, and
/// the command's output.
fn two_wipes(host: &Host, device: &str, platform: &str) -> (Value, Output) {
    let flows = ["first", "second"].map(|name| {
        let path = host.at(&format!("{name}.yaml"));
        std::fs::write(&path, format!("appId: {APP}\n---\n- clearState\n")).expect("a flow file");
        path
    });
    let port = a_runner().to_string();
    let [first, second] = &flows;
    let line = [
        "run",
        first,
        second,
        "--platform",
        platform,
        "--device",
        device,
        "--runner-port",
        &port,
        "--animations",
        "--json",
    ];
    let out = host.command(&line).output().expect("smix runs");
    let said = answers(&out);
    assert_eq!(said.len(), 2, "{}", text(&out));
    (said[1].clone(), out)
}

fn register(host: &Host, device: &str, kind: &str) {
    let out = host.run(&[
        "sim", "register", "made-up", "--device", device, "--kind", kind,
    ]);
    assert!(out.status.success(), "{}", text(&out));
}

/// How many calls the stand-ins were given that have both parts in them.
fn calls(asked: &[String], device: &str, part: &str) -> usize {
    asked
        .iter()
        .filter(|c| c.contains(device) && c.contains(part))
        .count()
}

/// The first call of a wipe on a simulator that takes something away.
const WIPE: &str = "simctl\\ spawn*defaults\\ delete*";

/// A simulator with the app installed.
fn with_the_app(host: &Host) -> String {
    let container = host.at("container");
    format!(
        "simctl\\ get_app_container*) echo '{container}'; exit 0;;\n{}",
        simulator(host)
    )
}

/// How many wipes of the app the simulator was asked for.
fn wipes(host: &Host) -> usize {
    let delete = format!("defaults delete {APP}");
    calls(&host.asked_xcrun(), SIMULATOR, &delete)
}

#[test]
fn a_simulator_simctl_lists_is_cleared_while_the_registry_does_not_open() {
    let host = Host::new("torn-simulator");
    let arms = format!(
        "{}\n{}",
        the_first_time(&host, WIPE, &tear(&host)),
        with_the_app(&host)
    );
    host.xcrun(&arms);
    register(&host, SIMULATOR, "simulator");
    let (said, out) = two_wipes(&host, SIMULATOR, "ios");
    still_torn(&host, &out);
    let wiped = wipes(&host);
    assert_eq!(wiped, 2, "{said}: {}", text(&out));
    let classes = recorded(&host);
    assert_eq!(classes.len(), 2, "{classes:?}");
    assert_ne!(classes[1].1, "REGISTRY_UNREADABLE", "{classes:?}");
}

#[test]
fn an_emulator_is_cleared_while_the_registry_does_not_open() {
    let host = Host::new("torn-emulator");
    let arms = format!(
        "{}\n{}",
        the_first_time(&host, "*pm\\ clear*", &tear(&host)),
        listed()
    );
    host.adb(&arms);
    host.xcrun("");
    register(&host, "FAKEPHONE01", "physical-android");
    let claim = ["lease", "claim", "--device", EMULATOR, "--reason", "a test"];
    let out = host.run(&claim);
    assert!(out.status.success(), "{}", text(&out));
    let (said, out) = two_wipes(&host, EMULATOR, "android");
    still_torn(&host, &out);
    let wiped = calls(&host.asked(), EMULATOR, "pm clear");
    assert_eq!(wiped, 2, "{said}: {}", text(&out));
}

/// The second flow stopped asking simctl, for the machine, with nothing
/// sent to the simulator after the first flow's wipe.
fn stopped_asking_simctl(host: &Host, said: &Value, out: &Output) {
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let words = said.to_string();
    assert!(words.contains("simctl"), "{said}");
    assert!(words.contains(LIST_FAILS), "{said}");
    assert!(!words.contains("sim register"), "{said}");
    let wiped = wipes(host);
    assert_eq!(wiped, 1, "{said}: {}", text(out));
    let classes = recorded(host);
    assert_eq!(classes.len(), 2, "{classes:?}");
    let second = ("second".to_string(), "SIMCTL_UNANSWERED".to_string());
    assert_eq!(classes[1], second, "{said}");
}

#[test]
fn a_device_simctl_does_not_answer_for_is_not_cleared() {
    let host = Host::new("simctl-unanswered");
    let fail = format!("touch '{}'", host.at("list-fails"));
    let arms = format!(
        "{}\n{}",
        the_first_time(&host, WIPE, &fail),
        with_the_app(&host)
    );
    host.xcrun(&arms);
    let (said, out) = two_wipes(&host, SIMULATOR, "ios");
    stopped_asking_simctl(&host, &said, &out);
}

#[test]
fn a_torn_registry_and_simctl_unanswering_are_both_said() {
    let host = Host::new("torn-and-unanswered");
    let both = format!("{}; touch '{}'", tear(&host), host.at("list-fails"));
    let arms = format!(
        "{}\n{}",
        the_first_time(&host, WIPE, &both),
        with_the_app(&host)
    );
    host.xcrun(&arms);
    register(&host, SIMULATOR, "simulator");
    let (said, out) = two_wipes(&host, SIMULATOR, "ios");
    stopped_asking_simctl(&host, &said, &out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let torn = book(&host).display().to_string();
    assert!(stderr.contains(&torn), "{stderr}");
}

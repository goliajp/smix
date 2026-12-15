//! A phone whose registry could not be read any more when the next flow of
//! a command began is not taken for a simulator: the flow stops before
//! anything is sent to the phone, whatever its steps are, and says that the
//! registry could not be read.
//!
//! The phones are made up, in a registry of the test's own, and adb and
//! xcrun are stand-ins that write down what they were asked.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_scope_is_taken_in_turn::text;
use super::an_opt_in_taken_back_between_two_flows::recorded;
use serde_json::Value;
use std::net::TcpListener;
use std::process::Output;

const ANDROID: &str = "FAKEPHONE01";
const IPHONE: &str = "00000000-0000000000C12BFD";
/// What the stand-in simctl lists: no simulator at all.
const NO_SIMULATORS: &str = "simctl\\ list\\ devices*) echo '{\"devices\":{}}'; exit 0;;";

/// The registry this machine keeps its devices in.
pub(super) fn book(host: &Host) -> std::path::PathBuf {
    host.machine.join("devices")
}

/// Write the registry at `book` over so that it does not open.
pub(super) fn tear(book: &std::path::Path) {
    let _ = std::fs::remove_dir_all(book.join("kv"));
    std::fs::write(book.join("sims.json"), "{ not json").expect("written over");
}

/// `phone` registered as `kind` and opted in, with simctl listing nothing.
fn host(tag: &str, phone: &str, kind: &str) -> Host {
    let host = Host::with_adb(
        tag,
        &format!("devices*) echo 'List of devices attached'; echo '{ANDROID}\tdevice'; exit 0;;"),
    );
    host.xcrun(NO_SIMULATORS);
    for line in [
        [
            "sim", "register", "made-up", "--device", phone, "--kind", kind,
        ]
        .as_slice(),
        &["sim", "allow-destructive", "--device", phone],
    ] {
        let out = host.run(line);
        assert!(out.status.success(), "{line:?}: {}", text(&out));
    }
    host
}

/// A runner that is asked once, tears the registry, and hangs up; it
/// answers how many calls each stand-in had been given by then.
fn a_runner_that_tears_it(host: &Host) -> (u16, std::thread::JoinHandle<(usize, usize)>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let book = book(host);
    let logs = [
        host.dir.path().join("adb.log"),
        host.dir.path().join("xcrun.log"),
    ];
    let asked = std::thread::spawn(move || {
        let (asking, _) = listener.accept().expect("the first flow asks");
        tear(&book);
        let count =
            |log: &std::path::Path| std::fs::read_to_string(log).map_or(0, |l| l.lines().count());
        let before = (count(&logs[0]), count(&logs[1]));
        drop(asking);
        before
    });
    (port, asked)
}

/// Every JSON object on stdout, one for each flow.
fn answers(out: &Output) -> Vec<Value> {
    serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}: {}", text(out)))
}

/// Run `steps` as two flows on `phone`, the registry torn when the first
/// reaches its runner; the second flow's answer and every call a stand-in
/// was given for `phone` after the tear.
fn two_flows(host: &Host, phone: &str, steps: &str) -> (Value, Vec<String>) {
    let flows = ["first", "second"].map(|name| {
        let path = host.at(&format!("{name}.yaml"));
        std::fs::write(&path, format!("appId: {APP}\n---\n{steps}\n")).expect("a flow file");
        path
    });
    let (port, asked) = a_runner_that_tears_it(host);
    let port = port.to_string();
    let [first, second] = &flows;
    let line = [
        "run",
        first,
        second,
        "--device",
        phone,
        "--runner-port",
        &port,
        "--json",
    ];
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let (adb, xcrun) = asked.join().expect("the runner was asked once");
    let said = answers(&out);
    assert_eq!(said.len(), 2, "{}", text(&out));
    let sent: Vec<String> = host.asked()[adb..]
        .iter()
        .chain(&host.asked_xcrun()[xcrun..])
        .filter(|call| call.contains(phone))
        .cloned()
        .collect();
    (said[1].clone(), sent)
}

/// The second flow stopped reading the registry, for the machine.
fn stopped_reading_the_registry(host: &Host, said: &Value) {
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let words = said.to_string();
    assert!(words.contains(&book(host).display().to_string()), "{said}");
    assert!(words.contains("could not be read"), "{said}");
    assert!(!words.contains("sim register"), "{said}");
    let classes = recorded(host);
    assert_eq!(classes.len(), 2, "{classes:?}");
    assert_ne!(classes[0].1, "REGISTRY_UNREADABLE", "{classes:?}");
    let second = ("second".to_string(), "REGISTRY_UNREADABLE".to_string());
    assert_eq!(classes[1], second, "{said}");
}

#[test]
fn an_iphone_whose_registry_tore_is_not_cleared_as_a_simulator() {
    let host = host("torn-iphone-wipe", IPHONE, "physical-ios");
    let (said, sent) = two_flows(&host, IPHONE, "- clearState");
    stopped_reading_the_registry(&host, &said);
    assert_eq!(sent, Vec::<String>::new());
}

#[test]
fn an_iphone_whose_registry_tore_is_not_driven_as_a_simulator() {
    let host = host("torn-iphone-tap", IPHONE, "physical-ios");
    let (said, sent) = two_flows(&host, IPHONE, "- tapOn: A");
    stopped_reading_the_registry(&host, &said);
    assert_eq!(sent, Vec::<String>::new());
}

#[test]
fn an_android_phone_whose_registry_tore_is_not_cleared() {
    let host = host("torn-android", ANDROID, "physical-android");
    let (said, sent) = two_flows(&host, ANDROID, "- clearState");
    stopped_reading_the_registry(&host, &said);
    assert_eq!(sent, Vec::<String>::new());
}

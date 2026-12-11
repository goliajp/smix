//! A result a command builds itself and ends `ok: false` says whose
//! failure it is, as the failure every other command prints does.
//!
//! `smix migrate missing.yaml --json` printed `{ "warnings": [], "ok":
//! false }`: the sentence was on stderr alone, and nothing said whether
//! the file or the flow in it was at fault. `smix status --json` with a
//! ledger it could not read, and a `cleanup --orphans` that could not put
//! a setting back, printed `ok: false` the same way.

use serde_json::Value;

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::cleanup_orphans_says_what_it_read::{SIMULATOR, place};
use super::status_answers_for_one_device::Machine;

const UNREADABLE: &str = "00000000-0000-4000-8000-00000000C1B7";

/// The causes of the items a result lists under `list`.
fn causes(said: &Value, list: &str) -> Vec<String> {
    said[list]
        .as_array()
        .unwrap_or_else(|| panic!("`{list}` is a list: {said}"))
        .iter()
        .map(|item| item["cause"].as_str().unwrap_or("<none>").to_string())
        .collect()
}

/// `out` exited 1 with a result that is not ok; the result.
fn failed(out: &std::process::Output, what: &str) -> Value {
    assert_eq!(out.status.code(), Some(1), "{what}: {}", text(out));
    let said = object(out, what);
    assert_eq!(said["ok"], false, "{what}: {said}");
    said
}

#[test]
fn a_result_that_is_not_ok_names_a_cause_and_each_item_that_failed_its_own() {
    let mut walked = 0;
    let host = Host::new("a-migrate");
    let bad = host.at("bad.yaml");
    let missing = host.at("missing.yaml");
    std::fs::write(&bad, "appId: [com.t\n---\n- tapOn: {\n").expect("write a flow");

    // a file of this machine that could not be read
    let said = failed(
        &host.run(&["migrate", &missing, "--json"]),
        "a missing file",
    );
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(causes(&said, "failed"), ["host"], "{said}");
    assert_eq!(said["failed"][0]["file"], missing.as_str(), "{said}");
    walked += 1;

    // a flow written wrong
    let said = failed(
        &host.run(&["migrate", &bad, "--json"]),
        "a flow that is not YAML",
    );
    assert_eq!(said["cause"], "flow", "{said}");
    assert_eq!(causes(&said, "failed"), ["flow"], "{said}");
    let message = said["failed"][0]["message"].as_str().expect("a sentence");
    assert!(message.contains("failed to parse"), "{said}");
    assert_eq!(said["why"], message, "the first failure's sentence: {said}");
    walked += 1;

    // several files: each its own cause, the result the first one's
    let said = failed(
        &host.run(&["migrate", &bad, &missing, "--json"]),
        "two files",
    );
    assert_eq!(said["cause"], "flow", "{said}");
    assert_eq!(causes(&said, "failed"), ["flow", "host"], "{said}");
    walked += 1;
    let said = failed(
        &host.run(&["migrate", &missing, &bad, "--json"]),
        "two files",
    );
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(causes(&said, "failed"), ["host", "flow"], "{said}");
    walked += 1;

    // a ledger of this machine that could not be read
    let machine = Machine::new();
    std::fs::write(machine.ledger_path(UNREADABLE), "{ not a ledger").expect("write");
    let said = failed(&machine.smix(&["status", "--json"]), "status");
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(causes(&said, "unreadable"), ["host"], "{said}");
    let message = said["unreadable"][0]["message"]
        .as_str()
        .expect("a sentence");
    assert!(message.contains(UNREADABLE), "{said}");
    walked += 1;

    // a setting that could not be put back, for a reason the tool gave
    let place = place("left-orphans", "Shutdown", 0);
    place.a_setting_left_changed(SIMULATOR);
    let said = failed(&place.smix(&["cleanup", "--orphans", "--json"]), "cleanup");
    assert_eq!(said["cause"], "unknown", "{said}");
    walked += 1;

    assert_eq!(walked, 6);
}

/// A read whose answer is no (no room, a metric past its baseline) ends
/// `ok: false` the same way, with its own fields kept.
#[test]
fn a_read_that_is_not_ok_names_a_cause_beside_its_own_fields() {
    let mut walked = 0;

    // this machine has no room for the device
    let host = Host::with_adb("no-room", "");
    // on a Mac the room is counted from the simulators simctl lists
    host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}';;");
    let out = host
        .command(&["sim", "budget", "--need", "phone", "--json"])
        .env("SMIX_DEVICE_BUDGET_GIB", "1")
        .output()
        .expect("smix runs");
    let said = failed(&out, "sim budget");
    assert_eq!(said["short"], serde_json::json!(["iPhone"]), "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    walked += 1;

    // a metric past its baseline: smix's code or the machine's load
    let dir = tempfile::tempdir().expect("a temp dir");
    let file = |name: &str, body: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, body).expect("write");
        path.display().to_string()
    };
    let base = file("base.json", r#"{"metrics":{"m":100.0}}"#);
    let current = file("current.json", r#"{"metrics":{"m":110.0}}"#);
    let out = host.run(&[
        "bench",
        "--baseline-file",
        &base,
        "--current-file",
        &current,
        "--json",
    ]);
    let said = failed(&out, "bench");
    assert!(said.get("verb").is_none(), "bench's own object: {said}");
    // a metric that got slower is smix's own code measured
    assert_eq!(said["cause"], "smix", "{said}");
    walked += 1;

    assert_eq!(walked, 2);
}

#[test]
fn a_status_that_read_everything_lists_nothing_unreadable_and_names_no_cause() {
    let machine = Machine::new();
    let out = machine.smix(&["status", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "status");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["unreadable"], serde_json::json!([]), "{said}");
    assert!(said.get("cause").is_none(), "{said}");
}

/// Every Rust source under `dir`, as text.
fn sources(dir: &std::path::Path, into: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("a source directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(std::fs::read_to_string(&path).expect("a source file"));
        }
    }
}

/// What follows each `call` in `text`, with the whitespace before it cut.
fn arguments<'a>(text: &'a str, call: &str) -> Vec<&'a str> {
    text.match_indices(call)
        .map(|(at, _)| text[at + call.len()..].trim_start())
        .collect()
}

/// A result is failed only through a call that takes the cause, and no
/// read is printed with a literal `false` in place of one.
#[test]
fn no_result_is_failed_without_a_cause() {
    let mut read = Vec::new();
    sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut read,
    );
    let all: Vec<&str> = read
        .iter()
        .flat_map(|text| arguments(text, ".failed("))
        .collect();
    // a constant, or a value named for what it is: never the sentence
    let with_cause = all
        .iter()
        .filter(|a| {
            a.starts_with("Cause::")
                || a.starts_with("first.cause,")
                || a.starts_with("error.whose(),")
                || a.starts_with("cause, why)")
        })
        .count();
    // the commands' six and the two the result's own tests make
    assert_eq!(all.len(), 8, "calls of `.failed(`");
    assert_eq!(
        with_cause,
        all.len(),
        "calls of `.failed(` that name a cause"
    );
    // the scan below finds the reads there are: one that found none would
    // pass whatever they print
    let reads: usize = ["print_read(", "print_read_compact("]
        .iter()
        .flat_map(|call| read.iter().flat_map(move |text| arguments(text, call)))
        .count();
    assert_eq!(reads, 30, "reads printed through `print_read`");
    let bare: usize = ["print_read(", "print_read_compact("]
        .iter()
        .flat_map(|call| read.iter().flat_map(move |text| arguments(text, call)))
        .filter(|a| a.starts_with("false"))
        .count();
    assert_eq!(bare, 0, "reads printed with a literal `false`");
    // a read printed with a condition for `ok` can end false with no cause
    let conditional: usize = ["print_read(", "print_read_compact("]
        .iter()
        .flat_map(|call| read.iter().flat_map(move |text| arguments(text, call)))
        .filter(|a| !a.starts_with("true"))
        .count();
    // none: the four there were (`wait-for`, `authoring suggest`,
    // `authoring diff-tree`, a `run` over several machines) print `true`
    // for an answer and a failure with its cause otherwise
    assert_eq!(conditional, 0, "reads printed with a condition for `ok`");
}

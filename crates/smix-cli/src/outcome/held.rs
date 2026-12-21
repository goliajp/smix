//! What every result is held to, for the tests that build one from each
//! value a command takes and each thing it can read afterwards.

use super::{Device, Outcome};
use smix_simctl::registry::DeviceKind;
use std::panic::{AssertUnwindSafe, catch_unwind};

mod a_phone_s_stop;
mod a_result_is_built_for_every_variant;
mod lifecycle_reads;

/// Every kind of device, each as a device a result names. A kind added to
/// the enum stops this compiling until it is matched here.
pub(crate) fn devices() -> Vec<Device> {
    let devices: Vec<Device> = DeviceKind::ALL
        .into_iter()
        .map(|kind| match kind {
            DeviceKind::Simulator
            | DeviceKind::Emulator
            | DeviceKind::PhysicalIos
            | DeviceKind::PhysicalAndroid => Device {
                id: "D".into(),
                kind,
            },
        })
        .collect();
    assert_eq!(devices.len(), 4, "a kind is missing from DeviceKind::ALL");
    devices
}

/// The causes a failing result can name: every one but `unknown`.
const PARTIES: [&str; 6] = ["flow", "app", "device", "host", "smix", "server"];

/// Build a result and hold it to what every result says: one JSON object,
/// `ok` exactly unless a reading differs and no switch accepted it, its
/// command's name, whether it was verified, and a reason exactly when it
/// was not. A build that panics is a failure of this check, named by `at`,
/// not an abort of the walk. Gives back the outcome it read, so a walk can
/// count the kinds it built.
pub(crate) fn held(
    verb: &str,
    yes: bool,
    at: &str,
    build: impl FnOnce() -> Outcome,
) -> Option<&'static str> {
    let built = catch_unwind(AssertUnwindSafe(build));
    assert!(built.is_ok(), "{at}: building the result panicked");
    let Ok(result) = built else { return None };
    let json = serde_json::to_value(&result).expect("a result serializes");
    let object = json.as_object().unwrap_or_else(|| panic!("{at}: {json}"));
    let outcome = ["matched", "unread", "differs"]
        .into_iter()
        .find(|word| object["readOutcome"] == *word)
        .unwrap_or_else(|| panic!("{at}: no outcome of the three: {json}"));
    assert_eq!(object["verified"], outcome == "matched", "{at}: {json}");
    let ok = !(outcome == "differs" && !object.contains_key("allowedBy"));
    assert_eq!(object["ok"], ok, "{at}: {json}");
    if !ok {
        let cause = object["cause"].as_str().unwrap_or_default();
        assert!(PARTIES.contains(&cause), "{at}: {json}");
    }
    let read = object.get("read").is_some_and(|read| !read.is_null());
    assert_eq!(read, outcome == "differs", "{at}: {json}");
    assert_eq!(object.contains_key("read"), read, "{at}: {json}");
    assert_eq!(object["verb"], verb, "{at}: {json}");
    assert_eq!(object["verified"], yes, "{at}: {json}");
    if let Some(reads) = object.get("lastReads") {
        assert!(two_reads(reads), "{at}: not two reads: {json}");
        assert_eq!(outcome, "unread", "{at}: {json}");
        assert!(!object.contains_key("misses"), "{at}: {json}");
    }
    if let Some(misses) = object.get("misses") {
        let rows = misses.as_array().unwrap_or_else(|| panic!("{at}: {json}"));
        assert!(!rows.is_empty(), "{at}: {json}");
        rows.iter().for_each(|row| row_held(row, at));
        let differs = rows.iter().any(|row| row["readOutcome"] == "differs");
        assert_eq!(outcome == "differs", differs, "{at}: {json}");
    }
    match object["why"].as_str() {
        Some(why) => assert!(!yes && !why.trim().is_empty(), "{at}: {json}"),
        None => assert!(yes && object["why"].is_null(), "{at}: {json}"),
    }
    Some(outcome)
}

fn two_reads(reads: &serde_json::Value) -> bool {
    reads
        .as_array()
        .is_some_and(|reads| reads.len() == 2 && reads.iter().all(|read| !read.is_null()))
}

/// A row of `misses`: six keys, or seven with `lastReads` last on a row
/// still changing; `read` null exactly on a row that was not read.
fn row_held(row: &serde_json::Value, at: &str) {
    const SIX: [&str; 6] = ["setting", "asked", "read", "readOutcome", "cause", "why"];
    let keys: Vec<&str> = row
        .as_object()
        .unwrap_or_else(|| panic!("{at}: {row}"))
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = SIX.to_vec();
    if let Some(reads) = row.get("lastReads") {
        assert!(two_reads(reads), "{at}: {row}");
        assert_eq!(row["readOutcome"], "unread", "{at}: {row}");
        sorted.push("lastReads");
    }
    let mut got = keys.clone();
    got.sort_unstable();
    sorted.sort_unstable();
    assert_eq!(got, sorted, "{at}: {row}");
    let unread = row["readOutcome"] == "unread";
    assert!(unread || row["readOutcome"] == "differs", "{at}: {row}");
    assert_eq!(row["read"].is_null(), unread, "{at}: {row}");
}

/// The keys a failing `differs` has on every surface: a result's and a
/// fill's failure print the same five.
pub(crate) const FAILING_DIFFERS: [&str; 5] = ["ok", "cause", "readOutcome", "verb", "read"];

/// What `verb` printed fails on a reading that differs: the five keys, a
/// cause that names a party, the value read, and the sentence beside it.
pub(crate) fn fails_on_what_it_read(printed: &serde_json::Value, verb: &str) {
    for key in FAILING_DIFFERS {
        assert!(printed.get(key).is_some(), "{key}: {printed}");
    }
    assert_eq!(printed["ok"], false, "{printed}");
    let cause = printed["cause"].as_str().unwrap_or_default();
    assert!(PARTIES.contains(&cause), "{printed}");
    assert_eq!(printed["readOutcome"], "differs", "{printed}");
    assert_eq!(printed["verb"], verb, "{printed}");
    assert!(!printed["read"].is_null(), "{printed}");
    let sentence = printed.get("why").or_else(|| printed.get("message"));
    let said = sentence
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    assert!(!said.trim().is_empty(), "{printed}");
}

/// [`fails_on_what_it_read`] of a command's result.
pub(crate) fn result_fails_on_what_it_read(result: Outcome, verb: &str) {
    let printed = serde_json::to_value(&result).expect("a result serializes");
    fails_on_what_it_read(&printed, verb);
}

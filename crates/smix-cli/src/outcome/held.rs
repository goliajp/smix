//! What every result is held to, for the tests that build one from each
//! value a command takes and each thing it can read afterwards.

use super::{Device, Outcome};
use smix_simctl::registry::DeviceKind;
use std::panic::{AssertUnwindSafe, catch_unwind};

mod a_result_is_built_for_every_variant;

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

/// Build a result and hold it to what every result says: one JSON object,
/// `ok`, its command's name, whether it was verified, and a reason exactly
/// when it was not. A build that panics is a failure of this check, named
/// by `at`, not an abort of the walk.
pub(crate) fn held(verb: &str, yes: bool, at: &str, build: impl FnOnce() -> Outcome) {
    let built = catch_unwind(AssertUnwindSafe(build));
    assert!(built.is_ok(), "{at}: building the result panicked");
    let Ok(result) = built else { return };
    let json = serde_json::to_value(&result).expect("a result serializes");
    let object = json.as_object().unwrap_or_else(|| panic!("{at}: {json}"));
    assert_eq!(object["ok"], true, "{at}: {json}");
    assert_eq!(object["verb"], verb, "{at}: {json}");
    assert_eq!(object["verified"], yes, "{at}: {json}");
    if let Some(reads) = object.get("lastReads") {
        let two = reads
            .as_array()
            .is_some_and(|reads| reads.len() == 2 && reads.iter().all(|read| !read.is_null()));
        assert!(two, "{at}: not two reads: {json}");
        assert_eq!(object["readOutcome"], "unread", "{at}: {json}");
        assert!(!object.contains_key("misses"), "{at}: {json}");
    }
    match object["why"].as_str() {
        Some(why) => assert!(!yes && !why.trim().is_empty(), "{at}: {json}"),
        None => assert!(yes && object["why"].is_null(), "{at}: {json}"),
    }
}

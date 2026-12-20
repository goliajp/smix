//! `sim orientation` on a simulator that does not fold, whose runner reads
//! the device turned one way at one look and another at the next: only an
//! orientation read as asked at every look for the span is verified.

use super::a_device_change_is_read_back::{Host, read_back};
use super::a_later_look_reads_what_a_command_set::{changed, looks_after};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok};
use super::plain_runner::runner;
use serde_json::{Value, json as value};
use std::time::Duration;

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
pub(super) fn turned_to_portrait(name: &str, reads: &[&str]) -> (Value, Duration, usize) {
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
    // one look the old way, then looks a rest apart until the span has
    // passed, and one read of the app's frame after them
    assert!((4..=8).contains(&looks), "{looks} reads of the orientation");
}

#[test]
fn a_simulator_that_reads_as_asked_at_every_look_is_verified_after_the_span() {
    let (said, took, looks) = turned_to_portrait("orientation-staying", &["portrait"]);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["orientation"], "portrait", "{said}");
    assert!(took >= STAYS, "it returned after {took:?}: {said}");
    // the last read is of the app's frame
    assert!((3..=7).contains(&looks), "{looks} reads of the orientation");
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

/// A runner that read the device back after its turn and refused it, the
/// device reporting portrait: the read did not match, it is the device's,
/// and it is not a failure of the command.
#[test]
fn a_turn_the_runner_refused_with_a_read_is_a_read_that_did_not_match() {
    let host = Host::new("orientation-refused-with-a-read");
    host.xcrun(&format!(
        "devicectl*displays*) \
         echo '{{\"result\":{{\"displays\":[{{\"displayId\":1,\"primary\":true}}]}}}}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let refused = value!({
        "ok": false, "orientation": "landscapeLeft", "read": "portrait", "previousRead": "portrait",
    });
    let (port, asked) = runner(&[("/set-orientation", json(refused))], ok());
    let port = port.to_string();
    let (said, _) = changed(
        &host,
        &[
            "sim",
            "orientation",
            "landscapeLeft",
            "--device",
            SIMULATOR,
            "--runner-port",
            &port,
        ],
    );
    read_back(&said, Err("the runner read the device back as portrait"));
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert_eq!(said["after"]["orientation"], "portrait", "{said}");
    // the device is the one that answered otherwise, as when
    // `/coordinate-space` reads the orientation otherwise
    assert_eq!(said["cause"], "device", "{said}");
    assert_eq!(said["ok"], false, "{said}");
    let asked = asked.methods();
    assert_eq!(
        looks_after(&asked, "POST /set-orientation", "GET /coordinate-space"),
        0,
        "the runner's own read is the answer: {asked:?}"
    );
}

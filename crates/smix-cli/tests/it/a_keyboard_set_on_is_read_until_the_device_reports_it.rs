//! `sim settings hardware-keyboard=on` connects the keyboard through
//! CoreSimulator and reads what the device reports through the runner
//! recorded for it. A debug build takes the stand-in that
//! `SMIX_HARDWARE_KEYBOARD_STAND_IN` names in place of CoreSimulator, so
//! these run on a machine without one; a release build has no stand-in.
#![cfg(debug_assertions)]

use super::a_device_change_is_read_back::{Host, read_back};
use super::a_later_look_reads_what_a_command_set::{changed_with, recorded};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok};
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json as value};
use smix_lease::Resource;
use smix_runner_client::HardwareKeyboard;
use std::time::Duration;

/// What `sim settings hardware-keyboard=on` answered on a booted
/// simulator whose runner reports `reports` at its reads of the keyboard
/// in turn, the last one from then on; how long it took, and how many
/// times the runner was read.
pub(super) fn switched_on(tag: &str, reports: &[HardwareKeyboard]) -> (Value, Duration, usize) {
    switched_on_over(tag, reports, false)
}

/// [`switched_on`], on a machine that has already written down the
/// keyboard as set on through smix when `already_on`.
fn switched_on_over(
    tag: &str,
    reports: &[HardwareKeyboard],
    already_on: bool,
) -> (Value, Duration, usize) {
    let (port, asked) = runner(&keyboard_reads(reports), ok());
    let (said, took) = switched(tag, "on", port, already_on);
    (said, took, keyboard_reads_of(&asked))
}

/// The runner's answers to its reads of the keyboard, reporting `reports`
/// in turn.
pub(super) fn keyboard_reads(reports: &[HardwareKeyboard]) -> Vec<(&'static str, Answer)> {
    reports
        .iter()
        .map(|keyboard| {
            let state = value!({
                "hardwareKeyboard": keyboard, "device": "simulator", "udid": SIMULATOR,
                "focused": null, "focusRead": false,
            });
            ("/keyboard-state", json(state))
        })
        .collect()
}

/// How many times `asked` was asked for the keyboard.
pub(super) fn keyboard_reads_of(asked: &Asked) -> usize {
    let reads = asked.methods();
    reads.iter().filter(|a| *a == "GET /keyboard-state").count()
}

/// What `sim settings hardware-keyboard=<word>` answered on a booted
/// simulator whose runner is recorded on `port`, and how long it took;
/// the keyboard written down as set on through smix first when
/// `already_on`.
pub(super) fn switched(tag: &str, word: &str, port: u16, already_on: bool) -> (Value, Duration) {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    if already_on {
        smix_lease::owners::keyboard::record_set(&host.machine, SIMULATOR)
            .expect("write down the keyboard as set on");
    }
    let proc = smix_lease::store::identify_self();
    let (bundle, log) = (None, None);
    let up = Resource::Runner {
        port,
        proc,
        bundle,
        log,
    };
    recorded(&host, SIMULATOR, up);
    let switched = host.at("switched");
    let setting = format!("hardware-keyboard={word}");
    let line = ["sim", "settings", "--device", SIMULATOR, &setting];
    let stand_in = [("SMIX_HARDWARE_KEYBOARD_STAND_IN", switched.as_str())];
    let (said, took) = changed_with(&host, &line, &stand_in);
    let written = std::fs::read_to_string(&switched).expect("the stand-in was written");
    assert_eq!(written, format!("{SIMULATOR} {word}\n"), "{said}");
    (said, took)
}

/// A device that never reports the keyboard connected is read until the
/// bound, and the change is not verified.
#[test]
fn a_keyboard_the_device_never_reports_connected_is_looked_for_until_the_bound() {
    let (said, took, reads) = switched_on("keyboard-staying", &[HardwareKeyboard::NotConnected]);
    read_back(&said, Err("hardware-keyboard was set to on"));
    assert_eq!(
        said["why"],
        format!(
            "hardware-keyboard was set to on and was not read back: hardware-keyboard was set \
             on for {SIMULATOR} through smix and the device now reports none connected; set it \
             again with `smix sim settings --device {SIMULATOR} hardware-keyboard=on`, after \
             looking until the 3 s bound"
        ),
        "{said}"
    );
    assert!(
        took >= Duration::from_secs(3),
        "it returned after {took:?}: {said}"
    );
    // one read before the change, and more than two after it
    assert!(reads > 3, "the runner was read {reads} times: {said}");
}

/// A keyboard already written down as set on, which the device reports
/// as not connected before the change and at the first two looks after
/// it, is read again until the device reports it: setting it again is
/// what the command's own sentence for that state tells the caller to do.
#[test]
fn a_keyboard_already_set_on_is_read_until_the_device_reports_it() {
    use HardwareKeyboard::{Connected, NotConnected};
    let reports = [NotConnected, NotConnected, NotConnected, Connected];
    let (said, _, reads) = switched_on_over("keyboard-again", &reports, true);
    read_back(&said, Ok(()));
    assert_eq!(
        said["after"]["settings"]["hardware-keyboard"], true,
        "{said}"
    );
    // one read before the change, then three looks after it
    assert_eq!(reads, 4, "the runner was read {reads} times: {said}");
}

/// What `sim settings hardware-keyboard=off` answered on a simulator whose
/// keyboard was set on through smix and whose runner reports `reports` in
/// turn; how long it took, and how many times the runner was read.
fn switched_off(tag: &str, reports: &[HardwareKeyboard]) -> (Value, Duration, usize) {
    let (port, asked) = runner(&keyboard_reads(reports), ok());
    let (said, took) = switched(tag, "off", port, true);
    (said, took, keyboard_reads_of(&asked))
}

/// A keyboard set off that the device still reports connected before the
/// change and at the first look after it is read again until the device
/// lets go: the device is compared, not this machine's record, which the
/// change has already cleared.
#[test]
fn a_keyboard_set_off_is_read_until_the_device_reports_it_gone() {
    use HardwareKeyboard::{Connected, NotConnected};
    let reports = [Connected, Connected, NotConnected];
    let (said, _, reads) = switched_off("keyboard-leaving", &reports);
    read_back(&said, Ok(()));
    assert_eq!(
        said["after"]["settings"]["hardware-keyboard"], false,
        "{said}"
    );
    // one read before the change, then two looks after it
    assert_eq!(reads, 3, "the runner was read {reads} times: {said}");
}

/// A keyboard set off that the device goes on reporting connected is read
/// until the bound, and the change is not verified.
#[test]
fn a_keyboard_set_off_the_device_still_reports_is_looked_for_until_the_bound() {
    let (said, took, reads) = switched_off("keyboard-staying-on", &[HardwareKeyboard::Connected]);
    read_back(&said, Err("hardware-keyboard was set to off"));
    assert_eq!(
        said["why"],
        "hardware-keyboard was set to off and the device still reports one connected, after \
         looking until the 3 s bound",
        "{said}"
    );
    assert!(
        took >= Duration::from_secs(3),
        "it returned after {took:?}: {said}"
    );
    // one read before the change, and more than two after it
    assert!(reads > 3, "the runner was read {reads} times: {said}");
}

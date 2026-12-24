//! `smix runner down --runner-port` names no device: the phone its row is
//! about may have been unregistered since, and an interrupt has the runner
//! close its session on that phone.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_phone_unregistered_while_a_command_runs::{IPHONE, host, unregister};
use super::a_scope_is_taken_in_turn::text;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::runner_down_two_live_rows::StandIn;
use serde_json::Value;
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource};

/// The runner of a phone nobody registered any more, on a port nothing
/// listens on.
fn recorded(host: &Host) -> (StandIn, NobodyListens) {
    let port = nobody_listens();
    let serving = StandIn::called("xcodebuild-of-a-phone", host.dir.path());
    let row = Resource::Runner {
        port: port.parse().expect("a port"),
        proc: serving.proc.clone(),
        bundle: None,
        log: None,
    };
    add_resource(&LeaseDir::at(host.machine.join("leases")), IPHONE, row).expect("a runner");
    (serving, port)
}

#[test]
fn a_runner_on_a_phone_that_was_unregistered_is_not_interrupted() {
    let host = host("down-by-port", IPHONE, "physical-ios", "");
    let (serving, port) = recorded(&host);
    unregister(&host.machine);
    let out = host.run(&["runner", "down", "--runner-port", &port, "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(serving.runs(), "{}", text(&out));
    let said: Value = serde_json::from_slice(&out.stdout).expect("one object");
    assert_eq!(said["cause"], "flow", "{said}");
    assert!(text(&out).contains(IPHONE), "{}", text(&out));
}

/// The same command where the phone is still registered.
#[test]
fn a_registered_phone_s_runner_is_ended() {
    let host = host("down-by-port-registered", IPHONE, "physical-ios", "");
    let (serving, port) = recorded(&host);
    let out = host.run(&["runner", "down", "--runner-port", &port]);
    assert!(!serving.runs(), "{}", text(&out));
}

/// A runner that has ended is interrupted by nobody: its row goes.
#[test]
fn an_ended_runner_s_row_goes_though_the_phone_was_unregistered() {
    let host = host("down-by-port-ended", IPHONE, "physical-ios", "");
    let (serving, port) = recorded(&host);
    drop(serving);
    unregister(&host.machine);
    let out = host.run(&["runner", "down", "--runner-port", &port]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let left = std::fs::read_to_string(host.machine.join(format!("leases/{IPHONE}.json")));
    assert!(
        !left.unwrap_or_default().contains("xcodebuild-of"),
        "still there"
    );
}

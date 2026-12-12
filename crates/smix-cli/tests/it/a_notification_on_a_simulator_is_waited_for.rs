//! `sim notification tap` on a simulator reads the app's delivered list
//! once, or with `--timeout-ms` until the notification is in it: one a
//! moment late is opened only when the caller said to wait.

use super::a_device_change_is_read_back::{Host, read_back};
use super::a_push_or_an_opened_notification_is_read_back::{
    DELIVERED_TO, ITS_STORE, copy_tree, once_touched, said, springboard, taps,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::ok;
use super::plain_runner::runner;
use std::path::{Path, PathBuf};

/// `sim notification tap --title T2` on the simulator, `extra` added.
fn line<'a>(port: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let line = [
        "sim",
        "notification",
        "tap",
        "--device",
        SIMULATOR,
        "--app",
        DELIVERED_TO,
        "--title",
        "T2",
        "--runner-port",
        port,
    ];
    [&line[..], extra].concat()
}

/// Where the simulator keeps its data on `host`.
fn data_of(host: &Host) -> PathBuf {
    host.machine
        .join("Library/Developer/CoreSimulator/Devices")
        .join(SIMULATOR)
        .join("data")
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../smix-simctl/tests/fixtures/notification-data")
}

#[test]
fn without_a_timeout_a_notification_not_yet_delivered_is_not_there() {
    let host = Host::new("notification-ios-once");
    host.xcrun(&simulator(&host));
    // no banner either: one on the screen would be touched in its place
    let (port, asked) = runner(&[("/tree", springboard(None))], ok());
    let port = port.to_string();
    let line = [line(&port, &[]), vec!["--json"]].concat();
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("it has none"), "{}", text(&out));
    assert_eq!(taps(&asked), 0, "{:?}", asked.methods());
}

/// The store is written half a second after the command starts; with a
/// bound it is read again until the notification is in it.
#[test]
fn with_a_timeout_a_notification_delivered_a_moment_late_is_opened() {
    let host = Host::new("notification-ios-waited");
    host.xcrun(&simulator(&host));
    let data = data_of(&host);
    let delivered = data
        .join("Library/UserNotifications")
        .join(ITS_STORE)
        .join("DeliveredNotifications.plist");
    let (port, asked) = runner(
        &[
            ("/tree", springboard(Some(("T2", "B1")))),
            ("/tap-at-norm-coord", ok()),
        ],
        ok(),
    );
    let gone = delivered.clone();
    once_touched(&asked, move || {
        std::fs::remove_file(&gone).expect("the fixture's copy is this test's");
    });
    let late = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        copy_tree(&fixture(), &data);
    });
    let port = port.to_string();
    let opened = said(&host, &line(&port, &["--timeout-ms", "10000"]));
    late.join().expect("the store was written");
    assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
    read_back(&opened, Ok(()));
    assert_eq!(opened["after"]["opened"], "T2", "{opened}");
}

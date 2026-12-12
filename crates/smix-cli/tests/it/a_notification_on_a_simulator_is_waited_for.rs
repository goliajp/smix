//! `sim notification tap` on a simulator reads the app's delivered list until
//! the notification is in it, so one a moment late is opened; with
//! `--timeout-ms 0` it reads the list once.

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
fn with_a_timeout_of_0_a_notification_not_yet_delivered_is_not_there() {
    let host = Host::new("notification-ios-once");
    host.xcrun(&simulator(&host));
    // no banner either: one on the screen would be touched in its place
    let (port, asked) = runner(&[("/tree", springboard(None))], ok());
    let port = port.to_string();
    let line = line(&port, &["--timeout-ms", "0", "--json"]);
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("it has none"), "{}", text(&out));
    assert_eq!(taps(&asked), 0, "{:?}", asked.methods());
}

#[test]
fn with_a_timeout_a_notification_delivered_a_moment_late_is_opened() {
    late_and_opened("notification-ios-waited", &["--timeout-ms", "10000"]);
}

#[test]
fn without_a_timeout_a_notification_delivered_a_moment_late_is_opened() {
    late_and_opened("notification-ios-default", &[]);
}

/// The store is written two seconds after the command starts, well after its
/// first read and well within its default bound; it is read again until the notification is in it.
fn late_and_opened(tag: &str, extra: &[&str]) {
    let host = Host::new(tag);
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
        std::thread::sleep(std::time::Duration::from_secs(2));
        copy_tree(&fixture(), &data);
    });
    let port = port.to_string();
    let opened = said(&host, &line(&port, extra));
    late.join().expect("the store was written");
    assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
    read_back(&opened, Ok(()));
    assert_eq!(opened["after"]["opened"], "T2", "{opened}");
}

/// The SpringBoard read a runner takes and never answers: the failure is
/// the machine's, it says how long each try was waited for, and it says
/// what to look at next, as every other read never answered does.
#[test]
#[ignore = "waits out every try of the /tree read at the route's full wait"]
fn a_tree_read_never_answered_says_what_to_look_at() {
    use super::an_act_is_read_back::json;
    let host = Host::new("notification-ios-unanswered");
    host.xcrun(&simulator(&host));
    copy_tree(&fixture(), &data_of(&host));
    let never = json(serde_json::json!({})).held_for(std::time::Duration::from_secs(3600));
    let (port, asked) = runner(&[("/tree", never)], ok());
    let port = port.to_string();
    let line = [line(&port, &[]), vec!["--json"]].concat();
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = super::a_json_answer_is_one_object::object(&out, "smix sim notification tap");
    assert_eq!(said["cause"], "host", "{said}");
    let reads = asked.methods();
    let tries = reads.iter().filter(|a| *a == "GET /tree").count();
    assert_eq!(tries, 3, "{said}");
    let tries = u32::try_from(tries).expect("a few tries");
    // the look reads SpringBoard's tree, an endpoint with a query of its
    // own, which has no fixed wait and takes the plain one
    let endpoint = "/tree?hollow=@probe";
    use smix_runner_client::route_limits::{plain_wait, route_wait};
    assert_eq!(route_wait(endpoint, false), None);
    let each = plain_wait();
    let secs = |d: std::time::Duration| d.as_secs_f64();
    assert_eq!(
        said["message"],
        format!(
            "the runner took the {endpoint} request and did not answer within {} s ({tries} \
             tries of {} s); {}",
            secs(each * tries),
            secs(each),
            smix_runner_client::NO_ANSWER_NEXT
        ),
        "{said}"
    );
}

//! `sim notification tap` on a simulator reads the app's delivered list until
//! the notification is in it, so one a moment late is opened; with
//! `--timeout-ms 0` it reads the list once. A banner shares no bundle ID
//! with the delivered list, so a title alone never causes a touch.

use super::a_device_change_is_read_back::{Host, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_push_or_an_opened_notification_is_read_back::{
    DELIVERED_TO, ITS_STORE, TAP, copy_tree, once_asked, said, springboard, taps,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::ok;
use super::every_command_answers_in_json::executable;
use super::plain_runner::{Answer, runner};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn line<'a>(port: &'a str, title: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let line = [
        "sim",
        "notification",
        "tap",
        "--device",
        SIMULATOR,
        "--app",
        DELIVERED_TO,
        "--title",
        title,
        "--runner-port",
        port,
    ];
    [&line[..], extra].concat()
}

const TREE: &str = "GET /tree";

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

fn delivered_file(data: &Path) -> PathBuf {
    data.join("Library/UserNotifications")
        .join(ITS_STORE)
        .join("DeliveredNotifications.plist")
}

/// Use the plist reader to publish the matching delivery on the second list read.
fn delivery_on_second_look(host: &Host, data: &Path) -> PathBuf {
    copy_tree(&fixture(), data);
    let delivered = delivered_file(data);
    let staged = delivered.with_file_name("staged.plist");
    std::fs::rename(&delivered, &staged).expect("stage the delivery");
    let library = data.join("Library/UserNotifications/Library.plist");
    let archived = library.with_file_name("archived.plist");
    std::fs::rename(&library, &archived).expect("keep the binary library");
    std::fs::write(&library, b"<?xml version=\"1.0\"?>").expect("route the lookup through plutil");
    let reads = host.dir.path().join("delivery-reads");
    let script = format!(
        "#!/bin/sh\n+         if [ -f '{reads}' ] && [ -f '{staged}' ]; then mv '{staged}' '{delivered}' || exit 1; fi\n+         printf 'read\\n' >> '{reads}'\n+         cat '{archived}'\n",
        reads = reads.display(),
        staged = staged.display(),
        delivered = delivered.display(),
        archived = archived.display(),
    );
    executable(&host.dir.path().join("bin/plutil"), &script);
    reads
}

fn read_count(reads: &Path) -> usize {
    std::fs::read_to_string(reads)
        .expect("the delivery list was read")
        .lines()
        .count()
}

#[test]
fn with_a_timeout_of_0_a_notification_not_yet_delivered_is_not_there() {
    let host = Host::new("notification-ios-once");
    host.xcrun(&simulator(&host));
    let reads = delivery_on_second_look(&host, &data_of(&host));
    let (port, asked) = runner(&[], ok());
    let port = port.to_string();
    let line = line(&port, "T2", &["--timeout-ms", "0", "--json"]);
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("it has none"), "{}", text(&out));
    assert_eq!(read_count(&reads), 1);
    assert!(asked.methods().is_empty(), "{:?}", asked.methods());
}

#[test]
fn with_a_timeout_a_notification_delivered_a_moment_late_is_opened() {
    late_and_opened("notification-ios-waited", &["--timeout-ms", "10000"]);
}

#[test]
fn without_a_timeout_a_notification_delivered_a_moment_late_is_opened() {
    late_and_opened("notification-ios-default", &[]);
}

fn late_and_opened(tag: &str, extra: &[&str]) {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    let data = data_of(&host);
    let delivered = delivered_file(&data);
    let reads = delivery_on_second_look(&host, &data);
    let unavailable = Answer::new("503 Service Unavailable", "{}");
    let (port, asked) = runner(
        &[
            (
                "/tree",
                springboard(Some(("T2", "B1"))).before_file_exists(delivered.clone(), unavailable),
            ),
            (
                "/tap-at-norm-coord",
                ok().held_for(Duration::from_millis(100)),
            ),
        ],
        ok(),
    );
    let gone = delivered.clone();
    once_asked(&asked, TAP, move || {
        std::fs::remove_file(&gone).expect("the fixture's copy is this test's");
    });
    let port = port.to_string();
    let opened = said(&host, &line(&port, "T2", extra));
    assert_eq!(taps(&asked), 1, "{:?}", asked.methods());
    assert_eq!(read_count(&reads), 3);
    read_back(&opened, Ok(()));
    assert_eq!(opened["after"]["opened"], "T2", "{opened}");
    let methods = asked.methods();
    let actions: Vec<_> = methods
        .iter()
        .map(String::as_str)
        .filter(|method| matches!(*method, TREE | TAP))
        .collect();
    assert_eq!(actions, [TREE, TAP], "{methods:?}");
}

#[test]
fn a_banner_without_a_delivery_from_the_requested_app_is_never_touched() {
    for (tag, timeout) in [("banner-only-once", "0"), ("banner-only-waited", "400")] {
        let host = Host::new(tag);
        host.xcrun(&simulator(&host));
        copy_tree(&fixture(), &data_of(&host));
        let title = "Undelivered";
        let (port, asked) = runner(&[("/tree", springboard(Some((title, "B1"))))], ok());
        let out = host
            .command(&line(
                &port.to_string(),
                title,
                &["--timeout-ms", timeout, "--json"],
            ))
            .env_remove("SMIX_RUNNER_PORT")
            .output()
            .expect("smix runs");
        let said = object(&out, "notification tap");
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert_eq!(said["cause"], "flow", "{said}");
        let message = said["message"].as_str().expect("message");
        assert!(
            message.contains("A banner title alone cannot establish which app sent it."),
            "{said}"
        );
        assert!(message.contains("it has 0: \"T2\", 1: \"T1\""), "{said}");
        assert!(asked.methods().is_empty(), "{:?}", asked.methods());
    }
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

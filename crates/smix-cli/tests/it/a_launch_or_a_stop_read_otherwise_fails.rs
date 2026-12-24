//! `sim launch` and `sim terminate` read through the SDK's launch and stop
//! reads: a reading that differs fails the command with the five keys
//! every surface gives it, and `--front` asks about the app named there.

use super::a_device_change_is_read_back::{APP, Host, USERS, done, listed, read_back};
use super::a_recorded_runner_that_does_not_answer_is_said::recorded_on;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{fails_on_what_it_read, json, ok};
use super::every_command_answers_in_json::EMULATOR;
use super::one_launch_read::{said_by, said_for_no_process};
use super::plain_runner::runner;
use serde_json::json;

fn job(pid: &str) -> String {
    format!("printf '%s\\t0\\t%s\\n' {pid} 'UIKitApplication:{APP}[ab12][rb-legacy]'; exit 0")
}

fn on_a_simulator(host: &Host, launchctl: &str) {
    host.xcrun(&format!(
        "simctl\\ launch*) echo '{APP}: 4242'; exit 0;;\n\
         simctl\\ spawn*launchctl\\ list*) {launchctl};;\n{}",
        simulator(host)
    ));
}

const UNREAD_IN_TIME: &str =
    "XCUITest did not say within the runner's 7 s whether the app is in front";

const STARTED: &str = "*resolve-activity*) echo 'com.example.app/.Main'; exit 0;;\n\
     *am\\ start*) echo 'Status: ok'; echo 'Activity: com.example.app/.Main'; \
     echo 'TotalTime: 100'; echo 'Complete'; exit 0;;";

#[test]
fn a_simulator_launch_whose_app_has_no_process_fails_with_what_it_read() {
    let host = Host::new("launch-no-process");
    on_a_simulator(&host, &job("-"));
    let said = done(
        &host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    );
    fails_on_what_it_read(&said, "sim launch");
    assert_eq!(said["read"], json!({ "running": null }), "{said}");
    assert_eq!(said["cause"], "app", "{said}");
    assert_eq!(
        said_by(&said),
        said_for_no_process(SIMULATOR, APP),
        "{said}"
    );
}

#[test]
fn an_emulator_launch_with_nothing_resumed_and_no_process_fails_with_what_it_read() {
    let host = Host::new("launch-nothing-resumed");
    host.adb(&format!(
        "{STARTED}\n\
         *dumpsys\\ activity\\ activities*) echo '  ResumedActivity: null'; exit 0;;\n\
         *pidof*) exit 1;;\n{USERS}\n{}",
        listed()
    ));
    let said = done(
        &host,
        &["sim", "launch", "--device", EMULATOR, "--app", APP],
    );
    fails_on_what_it_read(&said, "sim launch");
    assert_eq!(said["read"], json!({ "resumed": null }), "{said}");
    assert_eq!(said["cause"], "app", "{said}");
}

#[test]
fn a_stop_whose_process_stays_fails_with_what_it_read() {
    let host = Host::with_adb(
        "stop-stays",
        &format!("{}\n*pidof*) echo 4242; exit 0;;\n{USERS}", listed()),
    );
    let said = done(
        &host,
        &["sim", "terminate", "--device", EMULATOR, "--app", APP],
    );
    fails_on_what_it_read(&said, "sim terminate");
    assert_eq!(said["read"], true, "{said}");
}

/// With `--front`, XCUITest is asked about that app, and the launch is
/// verified when it is in front, whatever the launched app's process does.
#[test]
fn front_names_the_app_the_launch_is_read_for() {
    let front = "com.apple.Preferences";
    let mut checked = 0;
    for (seen, of, want) in [
        ("running-foreground", Some(front), Ok(())),
        ("running-foreground", None, Err("an older runner")),
        ("running-background", Some(front), Err("in the background")),
        ("not-answered", Some(front), Err(UNREAD_IN_TIME)),
    ] {
        let host = Host::new("launch-front");
        // the launched app hands over and leaves
        on_a_simulator(&host, &job("-"));
        let mut answer = json!({ "seen": seen });
        if let Some(of) = of {
            answer["of"] = of.into();
        }
        let (port, asked) = runner(&[("/app/launched", json(answer))], ok());
        recorded_on(&host, SIMULATOR, "runner", port);
        let said = done(
            &host,
            &[
                "sim", "launch", "--device", SIMULATOR, "--app", APP, "--front", front,
            ],
        );
        read_back(&said, want);
        if seen == "running-background" {
            fails_on_what_it_read(&said, "sim launch");
            assert_eq!(said["read"], "running-background", "{said}");
            assert_eq!(said["cause"], "device", "{said}");
        }
        if want.is_ok() {
            assert_eq!(said["after"]["front"], front, "{said}");
            assert_eq!(said["readOnce"], true, "{said}");
        }
        assert!(said["after"].get("running").is_none(), "{said}");
        let launched = asked
            .lock()
            .expect("the log")
            .iter()
            .find(|(target, _)| target.ends_with("/app/launched"))
            .map(|(_, body)| body.clone())
            .expect("the runner was asked about the front");
        assert_eq!(
            launched,
            json!({ "bundleId": APP, "front": front }),
            "{said}"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// The runner says `not-answered` when XCUITest was held for its bound, or for so
/// much of it that the look was cut short: the
/// launch passes unverified, and nothing claims XCUITest was read.
#[test]
fn a_launch_whose_runner_got_no_word_in_its_bound_is_unread() {
    let host = Host::new("launch-not-answered");
    on_a_simulator(&host, &job("4242"));
    let answer = json!({ "ok": true, "seen": "not-answered", "of": APP });
    let (port, _) = runner(&[("/app/launched", json(answer))], ok());
    recorded_on(&host, SIMULATOR, "runner", port);
    let said = done(
        &host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    );
    read_back(&said, Err(UNREAD_IN_TIME));
    assert_eq!(said["readOutcome"], "unread", "{said}");
    assert_eq!(
        said["after"]["readThrough"], "the simulator's launchd",
        "{said}"
    );
}

/// A very slow launch that succeeds in the end: the runner's look came late,
/// behind another client's tree, with the app still in the background, and
/// the next read finds it in front. The word for that look passes unread; the
/// word of a whole look, `running-background`, fails.
#[test]
fn a_slow_launch_whose_look_came_late_is_unread_and_then_in_front() {
    for (front, asks) in [
        (None, APP),
        (Some("com.apple.Preferences"), "com.apple.Preferences"),
    ] {
        let host = Host::new("launch-slow");
        on_a_simulator(&host, &job("4242"));
        let launch = |seen: &str| {
            let answer = json!({ "ok": true, "seen": seen, "of": asks });
            let (port, _) = runner(&[("/app/launched", json(answer))], ok());
            recorded_on(&host, SIMULATOR, "runner", port);
            let mut args = vec!["sim", "launch", "--device", SIMULATOR, "--app", APP];
            if let Some(front) = front {
                args.extend(["--front", front]);
            }
            done(&host, &args)
        };
        let late = launch("not-answered");
        assert_eq!(late["ok"], true, "{late}");
        assert_eq!(late["readOutcome"], "unread", "{late}");
        read_back(&late, Err(UNREAD_IN_TIME));
        read_back(&launch("running-foreground"), Ok(()));
        fails_on_what_it_read(&launch("running-background"), "sim launch");
    }
}

//! A command that does several things to a phone asks before each of them:
//! when the registration goes between two, the second is not begun.
//!
//! The phones are made up, in a registry of the test's own; adb and xcrun are
//! stand-ins that write down what they were asked, and take the registry away
//! when they are told to.
#![cfg(unix)]

use super::a_device_change_is_read_back::{APP, Host, USERS};
use super::a_phone_unregistered_while_a_command_runs::{ANDROID, IPHONE, OWNER, host, unregister};
use super::a_phone_whose_registry_tore_between_two_flows::{book, tear};
use super::a_scope_is_taken_in_turn::text;
use super::an_opt_in_taken_back_between_two_flows::recorded;
use super::host_state_is_read_back::a_process_that_has_ended;
use super::plain_runner::{Answer, runner_that};
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource, read};

/// What a stand-in runs to take the registry away.
fn lose(host: &Host) -> String {
    let book = book(host).display().to_string();
    format!("mv '{book}' '{book}.away'")
}

/// The stand-in adb with `arms`, and `phone` listed.
fn adb(host: &Host, arms: &str) {
    host.adb(&format!(
        "devices*) echo 'List of devices attached'; echo '{ANDROID}\tdevice'; exit 0;;\n{arms}"
    ));
}

// the app was ended while the phone was registered; what is not known is
// whether it is gone, and the look at that was not sent
#[test]
fn a_terminate_does_not_look_whether_the_app_ended() {
    let host = host("lost-terminate", ANDROID, "physical-android", "");
    let arms = format!("*force-stop*) {}; exit 0;;\n{USERS}", lose(&host));
    adb(&host, &arms);
    let out = host.run(&["sim", "terminate", "--device", ANDROID, "--app", APP]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("not verified"), "{}", text(&out));
    assert!(text(&out).contains(OWNER), "{}", text(&out));
    let asked = host.asked();
    assert!(
        asked.last().is_some_and(|l| l.contains("force-stop")),
        "{asked:?}"
    );
}

#[test]
fn a_cycle_neither_stops_nor_starts_a_runner() {
    let host = host("lost-cycle", IPHONE, "physical-ios", "");
    let machine = host.machine.to_path_buf();
    let (port, asked) = runner_that(move |path, _, _| match path {
        "/soft-cycle" => {
            unregister(&machine);
            // the client then waits for the port to answer again
            Answer::new("404 Not Found", "").hangs_up()
        }
        _ => Answer::new("200 OK", r#"{"ok":true}"#),
    });
    let leases = LeaseDir::at(host.machine.join("leases"));
    let row = Resource::Runner {
        port,
        proc: a_process_that_has_ended(),
        bundle: Some("dev.fixture".into()),
        log: None,
    };
    add_resource(&leases, IPHONE, row).expect("recorded");
    let out = host.run(&["runner", "cycle", "--device", IPHONE]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains(OWNER), "{}", text(&out));
    assert!(
        text(&out).contains(&format!("its runner on port {port}")),
        "{}",
        text(&out)
    );
    let targets = asked.targets();
    assert!(
        targets.last().is_some_and(|t| t == "POST /soft-cycle"),
        "{targets:?}"
    );
    let rows = read(&leases, IPHONE).expect("reads").expect("a ledger");
    let runners = rows.known_resources();
    let runners = runners.filter(|r| matches!(r, Resource::Runner { .. }));
    assert_eq!(runners.count(), 1, "the runner's row went");
}

/// One flow of `steps` against a runner answering by `answer`.
fn flow(host: &Host, phone: &str, steps: &str, port: u16) -> std::process::Output {
    let path = host.at("one.yaml");
    std::fs::write(&path, format!("appId: {APP}\n---\n{steps}\n")).expect("a flow file");
    let port = port.to_string();
    host.run(&[
        "run",
        &path,
        "--device",
        phone,
        "--runner-port",
        &port,
        "--no-launch",
        "--retry",
        "2",
    ])
}

// red when the refusal is taken for a runner that opens no session
#[test]
fn a_session_the_phone_was_lost_under_is_not_asked_about() {
    let host = host("lost-session", IPHONE, "physical-ios", "");
    let machine = host.machine.to_path_buf();
    let (port, asked) = runner_that(move |path, _, _| match path {
        "/session/open" => {
            unregister(&machine);
            Answer::new("500 X", r#"{"ok":false}"#)
        }
        _ => Answer::new("200 OK", r#"{"ok":true}"#),
    });
    let out = flow(&host, IPHONE, "- assertVisible: A", port);
    let targets = asked.targets();
    assert!(
        targets.last().is_some_and(|t| t == "POST /session/open"),
        "{targets:?}"
    );
    assert!(text(&out).contains(OWNER), "{}", text(&out));
    assert!(
        text(&out).contains(&format!("its runner on port {port}")),
        "{}",
        text(&out)
    );
    assert!(!text(&out).contains("retry #"), "{}", text(&out));
    let class = ("one".to_string(), "NOT_REGISTERED".to_string());
    assert_eq!(recorded(&host), [class]);
}

// red when the clean-up goes on over adb, or forgets what it had not put back
#[test]
fn settings_are_not_put_back_and_are_named() {
    let host = host("lost-settings", ANDROID, "physical-android", "");
    let (scale, night, puts) = (host.at("scale"), host.at("night"), host.at("puts"));
    std::fs::write(&scale, "1.0\n").expect("a value");
    std::fs::write(&night, "no\n").expect("a value");
    let third = format!(
        "echo put >> '{puts}'; [ $(grep -c put '{puts}') -lt 3 ] || {}",
        lose(&host)
    );
    let arms = format!(
        "*settings\\ put\\ system\\ font_scale*) for v; do :; done; echo \"${{v##* }}\" > '{scale}'; {third}; exit 0;;\n\
         *settings\\ get\\ system\\ font_scale*) cat '{scale}'; exit 0;;\n\
         *cmd\\ uimode\\ night\\ yes*) echo yes > '{night}'; echo 'Night mode: yes'; {third}; exit 0;;\n\
         *cmd\\ uimode\\ night\\ no*) echo no > '{night}'; echo 'Night mode: no'; {third}; exit 0;;\n\
         *cmd\\ uimode\\ night*) echo \"Night mode: $(cat '{night}')\"; exit 0;;"
    );
    adb(&host, &arms);
    let (port, _) = runner_that(|_, _, _| Answer::new("200 OK", r#"{"ok":true}"#));
    let steps = "- setEnvironment:\n    appearance: dark\n    textSize: extraLarge";
    let out = flow(&host, ANDROID, steps, port);
    let sent = std::fs::read_to_string(&puts).unwrap_or_default();
    assert_eq!(
        sent.lines().count(),
        3,
        "{}\n{:?}",
        text(&out),
        host.asked()
    );
    assert!(text(&out).contains(OWNER), "{}", text(&out));
    let said = text(&out);
    let named = said.split("the settings it changed (").nth(1);
    let named = named.and_then(|n| n.split(')').next()).unwrap_or_default();
    assert!(
        named.contains("appearance") && named.contains("textSize"),
        "{said}"
    );
}

// a registry that does not read says nothing about the phone, so it is
// treated as one that does not have it, and the words are the registry's
#[test]
fn a_registry_that_tears_during_a_flow_ends_it_too() {
    let host = host("lost-book", IPHONE, "physical-ios", "");
    let devices = book(&host);
    let (port, asked) = runner_that(move |path, _, _| match path {
        "/tree" => {
            tear(&devices);
            Answer::new("404 Not Found", "")
        }
        "/session/open" => Answer::new("200 OK", r#"{"sessionId":"S1","activatedOnce":true}"#),
        "/health" => Answer::new("200 OK", r#"{"ok":true}"#),
        _ => Answer::new("404 Not Found", ""),
    });
    let out = flow(&host, IPHONE, "- assertVisible: A\n- pressKey: Home", port);
    let said = text(&out);
    assert!(said.contains("could not be read"), "{said}");
    assert!(said.contains("nothing more was sent to it"), "{said}");
    let targets = asked.targets();
    let looks = targets.iter().filter(|t| t.starts_with("GET /tree"));
    assert_eq!(looks.count(), 1, "{targets:?}");
    assert!(!targets.iter().any(|t| t.contains("/session/close")));
}

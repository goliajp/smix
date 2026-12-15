//! What takes an app's data off a phone asks for the phone's opt-in
//! whichever way it comes, and a run asks before its first step.
//!
//! The phones are made up, in a registry of the test's own, and adb and
//! xcrun are stand-ins that write down what they were asked.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_scope_is_taken_in_turn::text;
use serde_json::Value;
use std::process::Output;

const ANDROID: &str = "FAKEPHONE01";
const IPHONE: &str = "00000000-0000000000C12BFE";
const PHONES: [(&str, &str); 2] = [(ANDROID, "physical-android"), (IPHONE, "physical-ios")];

fn host(tag: &str) -> Host {
    let host = Host::with_adb(
        tag,
        &format!("devices*) echo 'List of devices attached'; echo '{ANDROID}\tdevice'; exit 0;;"),
    );
    host.xcrun("");
    for (phone, kind) in PHONES {
        let named = format!("made-up-{kind}");
        let out = host.run(&["sim", "register", &named, "--device", phone, "--kind", kind]);
        assert!(out.status.success(), "register {phone}: {}", text(&out));
    }
    host
}

fn opt_in(host: &Host, phone: &str) {
    let out = host.run(&["sim", "allow-destructive", "--device", phone]);
    assert!(out.status.success(), "allow {phone}: {}", text(&out));
}

/// Every call that would have changed something on a phone.
fn changed(host: &Host) -> Vec<String> {
    const CHANGES: [&str; 7] = [
        "pm clear",
        "pm revoke",
        " uninstall ",
        "force-stop",
        "am start",
        "install",
        "process",
    ];
    host.asked()
        .into_iter()
        .chain(host.asked_xcrun())
        .filter(|call| CHANGES.iter().any(|c| call.contains(c)))
        .collect()
}

fn flow(host: &Host, name: &str, steps: &str) -> String {
    let path = host.at(name);
    std::fs::write(&path, format!("appId: {APP}\n---\n{steps}\n")).expect("a flow file");
    path
}

/// Every JSON object on stdout, one a flow or one for the command.
fn answers(out: &Output) -> Vec<Value> {
    serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}: {}", text(out)))
}

#[test]
fn every_way_to_clear_an_app_is_refused_the_same_on_either_phone() {
    let host = host("asked-first");
    let flows = [
        "- launchApp: { clearState: true }",
        "- launchApp: { clearKeychain: true }",
        "- clearState",
        "- clearKeychain",
        "- clearAppData",
        "- clearUserDefaults: { keys: [k] }",
        "- resetAppData: example://reset",
    ];
    let flows: Vec<String> = (1..)
        .zip(flows)
        .map(|(n, step)| flow(&host, &format!("wipe{n}.yaml"), step))
        .collect();
    let mut ways = vec![
        vec!["sim", "clear-data", "--app", APP],
        vec!["sim", "uninstall", "--app", APP],
        vec!["sim", "keychain-reset"],
    ];
    ways.extend(
        flows
            .iter()
            .map(|flow| vec!["run", flow, "--runner-port", "1"]),
    );
    let mut refused = 0;
    for way in &ways {
        for (phone, _) in PHONES {
            let mut line = way.clone();
            line.extend(["--device", phone, "--json"]);
            let out = host.run(&line);
            let at = format!("{line:?}: {}", text(&out));
            assert_eq!(out.status.code(), Some(1), "{at}");
            let said = &answers(&out)[0];
            assert_eq!(said["ok"], false, "{at}");
            assert_eq!(said["cause"], "flow", "{at}");
            let grant = format!("smix sim allow-destructive --device {phone}");
            assert!(said.to_string().contains(&grant), "{at}");
            let rule = "destructive actions are not allowed on it";
            assert!(said.to_string().contains(rule), "{at}");
            refused += 1;
        }
    }
    assert_eq!(refused, 20);
    assert_eq!(changed(&host), Vec::<String>::new());
}

/// The consent lets flows clear apps as well as the commands it was named
/// after, and the person giving it reads that when they give it.
#[test]
fn the_consent_says_what_it_lets_happen() {
    let host = host("what-it-allows");
    let out = host.run(&["sim", "allow-destructive", "--device", ANDROID]);
    let said = text(&out);
    for what in ["flows", "SDK", "apps and their data", "clipboard, location"] {
        assert!(said.contains(what), "{what}: {said}");
    }
    assert!(!said.contains("erase"), "no phone is erased: {said}");
}

#[test]
fn a_phone_opted_in_is_cleared() {
    let host = host("allowed");
    for (phone, _) in PHONES {
        opt_in(&host, phone);
    }
    let sends: [(&str, &str, &str); 3] = [
        ("clear-data", ANDROID, "pm clear"),
        ("uninstall", ANDROID, "uninstall"),
        ("uninstall", IPHONE, "device uninstall app"),
    ];
    for (verb, phone, sent) in sends {
        let out = host.run(&["sim", verb, "--device", phone, "--app", APP]);
        let said = changed(&host);
        assert!(
            said.iter().any(|c| c.contains(sent) && c.contains(phone)),
            "{verb} on {phone}: {said:?}\n{}",
            text(&out)
        );
    }
    let wipe = flow(&host, "wipe.yaml", "- clearState");
    for (phone, _) in PHONES {
        let out = host.run(&["run", &wipe, "--device", phone, "--runner-port", "1"]);
        // it went on to a runner nobody serves
        assert!(!out.status.success(), "{}", text(&out));
        assert!(!text(&out).contains("allow-destructive"), "{}", text(&out));
    }
}

#[test]
fn a_run_names_every_such_step_before_its_first_flow() {
    let host = host("whole-run");
    flow(&host, "reset.yaml", "- tapOn: A\n- clearState");
    let first = flow(&host, "first.yaml", "- tapOn: A");
    let second = flow(
        &host,
        "second.yaml",
        "- runFlow: reset.yaml\n- launchApp: { clearState: true }\n\
         - runFlow: { when: { visible: B }, commands: [clearState] }",
    );
    let out = host.run(&[
        "run",
        &first,
        &second,
        "--device",
        ANDROID,
        "--runner-port",
        "1",
        "--json",
    ]);
    let answers = answers(&out);
    assert_eq!(answers.len(), 2, "{}", text(&out));
    for said in &answers {
        assert_eq!(said["cause"], "flow", "{said}");
        let said = said.to_string();
        for step in ["reset.yaml step 2", "second.yaml step 2"] {
            assert_eq!(said.matches(step).count(), 1, "{step}: {said}");
        }
        // only the screen decides whether that one runs
        assert!(!said.contains("second.yaml step 3"), "{said}");
    }
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(changed(&host), Vec::<String>::new());
}

/// Each device of a run answers for itself: the phone opted in is gone on
/// with, and the other is refused with nothing sent to it.
#[test]
fn only_the_phone_not_opted_in_is_refused_in_a_run_over_two() {
    const ALLOWED: &str = "FAKEPHONE02";
    let host = host("two-phones");
    let arms = format!(
        "devices*) echo 'List of devices attached'; echo '{ANDROID}\tdevice'; \
         echo '{ALLOWED}\tdevice'; exit 0;;"
    );
    host.adb(&arms);
    let kind = "physical-android";
    let out = host.run(&[
        "sim", "register", "second", "--device", ALLOWED, "--kind", kind,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    opt_in(&host, ALLOWED);
    let one = flow(&host, "one.yaml", "- clearState");
    let two = flow(&host, "two.yaml", "- clearState");
    let runner = super::nobody_listens::nobody_listens();
    let out = host
        .command(&[
            "run",
            &one,
            &two,
            "--parallel",
            "2",
            "--device",
            ANDROID,
            "--also-device",
            ALLOWED,
        ])
        .env("SMIX_RUNNER_PORT", &runner)
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    for phone in [ANDROID, ALLOWED] {
        let dispatched = format!("smix run --parallel: sim {phone}");
        assert!(said.contains(&dispatched), "{phone}: {said}");
    }
    let grant = |phone: &str| format!("smix sim allow-destructive --device {phone}");
    assert!(said.contains(&grant(ANDROID)), "{said}");
    assert!(!said.contains(&grant(ALLOWED)), "{said}");
    let sent: Vec<String> = host
        .asked()
        .into_iter()
        .filter(|call| call.contains(ANDROID))
        .collect();
    assert_eq!(sent, Vec::<String>::new());
    // it got as far as its runner, which nobody serves
    assert!(said.contains("onnect"), "{said}");
}

#[test]
fn an_emulator_is_not_asked_about() {
    use super::every_command_answers_in_json::EMULATOR;
    let host = host("emulator");
    let wipe = flow(&host, "wipe.yaml", "- clearState");
    let out = host.run(&["run", &wipe, "--device", EMULATOR, "--runner-port", "1"]);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(!text(&out).contains("allow-destructive"), "{}", text(&out));
    host.run(&["sim", "clear-data", "--device", EMULATOR, "--app", APP]);
    let said = changed(&host);
    assert!(said.iter().any(|c| c.contains("pm clear")), "{said:?}");
}

#[test]
fn resetting_only_camera_does_not_ask_for_the_opt_in() {
    let host = host("reset-one-permission");
    let out = host.run(&[
        "sim",
        "permission",
        "--device",
        ANDROID,
        "--app",
        APP,
        "camera",
        "reset",
    ]);
    let said = text(&out);
    assert!(!said.contains("allow-destructive"), "{said}");
    let calls = host.asked();
    assert!(
        calls
            .iter()
            .any(|call| call.contains(&format!("shell pm revoke {APP} android.permission.CAMERA"))),
        "{calls:?}: {said}"
    );
    assert!(
        calls.iter().all(|call| !call.contains("reset-permissions")),
        "{calls:?}"
    );

    let one = flow(
        &host,
        "one-permission.yaml",
        "- setPermissions: { camera: unset }",
    );
    let runner = super::nobody_listens::nobody_listens();
    let out = host.run(&["run", &one, "--device", ANDROID, "--runner-port", &runner]);
    let said = text(&out);
    assert!(
        said.contains("onnect") && !said.contains("allow-destructive"),
        "{said}"
    );
}

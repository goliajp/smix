//! Every way an `App` clears an app, over the real device controls: what
//! adb and devicectl are asked for a phone without its opt-in, and with it.
//!
//! Its own test binary with one test: it sets `PATH` and the machine's
//! directory, which other tests in a shared binary would read. The phones
//! are made up, and adb and xcrun are stand-ins that write down what they
//! were asked.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use smix_adb::AdbClient;
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{
    AndroidDeviceControl, App, DeviceControl, ExpectationFailure, HttpRunnerClient, SimctlDriver,
};
use smix_simctl::registry::{RegisteredSim, SimRegistry};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::{Answer, runner};

const ANDROID: &str = "FAKEPHONE01";
const IPHONE: &str = "00000000-0000000000C12BFE";
const APP: &str = "com.example.app";

fn write_opt_in(book: &Path, allowed: bool) {
    for (phone, kind) in [(ANDROID, "physicalAndroid"), (IPHONE, "physicalIos")] {
        let row: RegisteredSim = serde_json::from_value(serde_json::json!({
            "deviceName": kind, "kind": kind, "udid": phone,
            "runtime": "", "deviceType": "",
        }))
        .expect("a registry row");
        SimRegistry::register(book, kind, row).expect("registered");
        if allowed {
            SimRegistry::allow_destructive(book, phone).expect("grant");
        } else {
            SimRegistry::revoke_destructive(book, phone).expect("revoke");
        }
    }
}

fn stand_in(dir: &Path, tool: &str) -> String {
    let path = dir.join(tool);
    // `pidof` and the rest answer nothing: no app is running
    let script = "#!/bin/sh\necho \"$*\" >> \"$0.log\"\n\
                  case \"$*\" in *install*|*'pm clear'*) echo Success;; esac\n";
    std::fs::write(&path, script).expect("the stand-in is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("made to run");
    path.to_str().expect("a utf-8 path").to_string()
}

/// What both tools were asked since the last look.
fn asked(dir: &Path) -> Vec<String> {
    ["adb.log", "xcrun.log"]
        .into_iter()
        .flat_map(|log| {
            let said = std::fs::read_to_string(dir.join(log)).unwrap_or_default();
            std::fs::write(dir.join(log), "").expect("the log is emptied");
            said.lines().map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
}

async fn clear(app: &App, way: &str) -> Result<(), ExpectationFailure> {
    let package = Some("Sample.app");
    match way {
        "clearAppData" => app.clear_app_data().await.map(|_| ()),
        "clearKeychain" => app
            .launch_fresh(APP, false, true, package, &[])
            .await
            .map(|_| ()),
        "clearUserDefaults" => app.clear_user_defaults(APP, &["k".into()]).await,
        "resetAppData" => app.reset_app_data_at("example://reset").await,
        "a forced reinstall" => app
            .launch_fresh(APP, true, false, package, &[])
            .await
            .map(|_| ()),
        other => panic!("no row clears by {other}"),
    }
}

/// The way, and what is sent to each phone that allows it; `None` where
/// that kind of phone has no such action.
const WAYS: [(&str, Option<&str>, Option<&str>); 5] = [
    ("clearAppData", Some("pm clear"), None),
    ("clearKeychain", None, None),
    ("clearUserDefaults", None, None),
    (
        "resetAppData",
        Some("example://reset"),
        Some("example://reset"),
    ),
    (
        "a forced reinstall",
        Some("uninstall"),
        Some("uninstall app"),
    ),
];

#[test]
fn a_phone_s_tools_are_asked_for_nothing_until_it_is_opted_in() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let dir = dir.path();
    let adb = stand_in(dir, "adb");
    stand_in(dir, "xcrun");
    let path = std::env::var("PATH").expect("a PATH");
    // SAFETY: this binary has one test and it has started no thread yet.
    unsafe {
        std::env::set_var("SMIX_MACHINE_DIR", dir);
        std::env::remove_var("SMIX_SIMS_JSON");
        std::env::set_var("PATH", format!("{}:{path}", dir.display()));
    }
    // a checkout's own book is looked for from the working directory up
    std::env::set_current_dir(dir).expect("the temp dir is entered");

    let (port, runner_asked) = runner(&[], Answer::new("200 OK", r#"{"ok":true}"#));
    let app = |phone: &str| {
        let mut client = HttpRunnerClient::new(port);
        client.set_session_id("s");
        client.set_target_bundle_id(APP);
        let control: Box<dyn DeviceControl> = if phone == ANDROID {
            Box::new(AndroidDeviceControl::with_client(AdbClient::with_binary(
                &adb,
            )))
        } else {
            Box::new(DevicectlClient::new(phone))
        };
        App::new_with(Box::new(SimctlDriver::new(client)), control)
            .with_udid(phone)
            .with_launch_fresh_force_reinstall(Some(true))
    };
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let book = dir.join("devices");
    let mut reached = 0;
    for (way, android, iphone) in WAYS {
        for (phone, sends) in [(ANDROID, android), (IPHONE, iphone)] {
            let at = format!("{way} on {phone}");
            write_opt_in(&book, false);
            let before = runner_asked.methods().len();
            let refused = runtime.block_on(clear(&app(phone), way)).expect_err(&at);
            let grant = format!("smix sim allow-destructive --device {phone}");
            assert!(refused.message.contains(&grant), "{at}: {refused}");
            assert_eq!(asked(dir), Vec::<String>::new(), "{at}");
            assert_eq!(runner_asked.methods().len(), before, "{at}");

            write_opt_in(&book, true);
            let answered = runtime.block_on(clear(&app(phone), way));
            let sent = asked(dir);
            match sends {
                Some(what) => {
                    let got = sent.iter().any(|c| c.contains(what) && c.contains(phone));
                    assert!(got, "{at}: {sent:?}, {answered:?}");
                    reached += 1;
                }
                None => {
                    let no = answered.expect_err(&at).message;
                    assert!(!no.contains("allow-destructive"), "{at}: {no}");
                    assert_eq!(sent, Vec::<String>::new(), "{at}");
                }
            }
        }
    }
    assert_eq!(reached, 5);

    SimRegistry::revoke_destructive(&book, IPHONE).expect("revoke only the iPhone");
    let bound = app(IPHONE).with_udid(ANDROID);
    let refused = runtime
        .block_on(bound.uninstall(APP))
        .expect_err("the bound device has no opt-in");
    assert!(refused.message.contains(IPHONE), "{refused}");
    assert_eq!(asked(dir), Vec::<String>::new());

    SimRegistry::unregister(&book, "physicalIos").expect("forget iPhone");
    let virtual_row = serde_json::from_value(serde_json::json!({
        "deviceName": "old row", "kind": "simulator", "udid": IPHONE,
        "runtime": "", "deviceType": "",
    }))
    .expect("old row");
    SimRegistry::register(&book, "old", virtual_row).expect("old virtual row");
    let refused = runtime
        .block_on(bound.uninstall(APP))
        .expect_err("a virtual row does not grant an opt-in to a physical phone");
    assert!(refused.message.contains(IPHONE), "{refused}");
    assert_eq!(asked(dir), Vec::<String>::new());
}

//! A phone's `App` carries a control that knows it is a phone, so what
//! changes a phone in a way its owner would miss is asked about first. The
//! ids are made up, and no registry row opts them in.

use super::plain_runner::{Answer, runner};
use smix_driver::Platform;
use smix_mcp::{Target, app_for};
use smix_sdk::consent;
use smix_sdk::device_control::ACTION_PLATFORMS;
use smix_simctl::DeviceControlError;
use smix_simctl::registry::DeviceKind;

const DEVICES: [(DeviceKind, &str, Platform); 4] = [
    (
        DeviceKind::Simulator,
        "00000000-0000-4000-8000-0000000007A1",
        Platform::Ios,
    ),
    (DeviceKind::Emulator, "emulator-6610", Platform::Android),
    (
        DeviceKind::PhysicalIos,
        "00008110-000A1B2C3D4E5F61",
        Platform::Ios,
    ),
    (
        DeviceKind::PhysicalAndroid,
        "R5CT0000FAKE",
        Platform::Android,
    ),
];

fn app(kind: DeviceKind, id: &str) -> smix_sdk::App {
    app_on(kind, id, 1)
}

fn app_on(kind: DeviceKind, id: &str, port: u16) -> smix_sdk::App {
    app_for(&Target {
        id: id.to_string(),
        kind,
        port,
    })
}

#[test]
fn each_kind_gets_its_own_driver_and_control() {
    let mut checked = 0;
    for (kind, id, platform) in DEVICES {
        let name = kind.word();
        let app = app(kind, id);
        let driver = app.driver().platform();
        assert!(
            driver == platform,
            "{name}: the driver's platform is {driver:?}"
        );
        let control = app.device().platform();
        assert!(
            control == platform,
            "{name}: the control's platform is {control:?}"
        );
        let physical = app.device().is_physical(id);
        assert!(
            physical == kind.is_physical(),
            "{name}: the control says is_physical is {physical}"
        );
        assert_eq!(app.udid(), Some(id), "{name}: the device the app is for");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[test]
fn a_phone_is_asked_before_every_action_that_asks() {
    let asking: Vec<&str> = ACTION_PLATFORMS
        .iter()
        .map(|(action, _)| *action)
        .filter(|action| consent::asks(action))
        .chain([consent::RESET_APP_DATA])
        .collect();
    assert_eq!(asking.len(), 12, "{asking:?}");
    let mut answered = 0;
    for (kind, id, _) in DEVICES {
        let name = kind.word();
        let app = app(kind, id);
        for action in &asking {
            let said = app.device().allows(id, action);
            if kind.is_physical() {
                match said {
                    Ok(()) => panic!("{name} {action}: allowed"),
                    Err(
                        DeviceControlError::OptInMissing { .. }
                        | DeviceControlError::OptInUnread { .. },
                    ) => {}
                    Err(other) => panic!("{name} {action}: refused for something else: {other}"),
                }
                assert!(app.may(action).is_err(), "{name} {action}: the app may");
            } else {
                said.unwrap_or_else(|e| panic!("{name} {action}: {e}"));
                app.may(action)
                    .unwrap_or_else(|e| panic!("{name} {action}: {e}"));
            }
            answered += 1;
        }
    }
    assert_eq!(answered, 48);
}

const CASE: &str = "SMIX_TEST_ADB_ASKED";
const NAME: &str = concat!(
    "a_session_app_is_built_from_the_device_s_kind::",
    "a_port_that_reaches_another_device_is_judged_by_the_kind_s_own_authority"
);
/// The device the stand-in runner says it runs on, none of [`DEVICES`].
const ANOTHER: &str = "00000000-0000-4000-8000-0000000007B2";
const ACTION: &str = "POST /hide-keyboard";

/// An iOS runner names its device in `/health`, so a port that reaches
/// another one is refused before the action. An Android runner names none;
/// adb is asked which device holds the port, and one that fails leaves the
/// port unchecked, not refused.
///
/// It runs again as its own process: adb is looked up once per process,
/// and here it must be a stand-in that writes down what it was asked.
#[test]
fn a_port_that_reaches_another_device_is_judged_by_the_kind_s_own_authority() {
    if let Some(asked_adb) = std::env::var_os(CASE) {
        tokio::runtime::Runtime::new()
            .expect("a runtime")
            .block_on(each_kind_asks(std::path::Path::new(&asked_adb)));
        return;
    }
    let sdk = tempfile::tempdir().expect("tempdir");
    let tools = sdk.path().join("platform-tools");
    std::fs::create_dir(&tools).expect("the temp dir is writable");
    let asked_adb = sdk.path().join("asked");
    std::fs::write(&asked_adb, "").expect("the temp dir is writable");
    // a child writes it: a file this process holds open for writing would be
    // held, until its exec, by a child another test's thread forks meanwhile
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(tools.join("adb"))
        .arg(format!("#!/bin/sh\necho \"$*\" >> \"${CASE}\"\nexit 1\n"))
        .status()
        .expect("sh runs");
    assert!(wrote.success(), "{wrote}");
    for (kind, id, _) in DEVICES.into_iter().filter(|(kind, ..)| kind.is_physical()) {
        let row = serde_json::json!({"deviceName": id, "kind": kind, "udid": id,
            "runtime": "", "deviceType": ""});
        smix_simctl::registry::SimRegistry::register(
            &sdk.path().join("devices"),
            kind.word(),
            serde_json::from_value(row).expect("a registry row"),
        )
        .expect("registered in the test's machine directory");
    }
    let out = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", NAME])
        .env("ANDROID_HOME", sdk.path())
        .env("SMIX_MACHINE_DIR", sdk.path())
        // nothing listens on port 1: the machine's adb server is not asked
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env_remove("ANDROID_SDK_ROOT")
        .env(CASE, &asked_adb)
        .output()
        .expect("the test binary runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    // the run that asked: not a filter that matched nothing
    assert!(said.contains("1 passed"), "{said}");
}

async fn each_kind_asks(asked_adb: &std::path::Path) {
    let mut checked = 0;
    for (kind, id, platform) in DEVICES {
        let name = kind.word();
        std::fs::write(asked_adb, "").expect("the temp dir is writable");
        let (port, asked) = runner(
            // the header rides on the status line, which is written as given
            &[(
                "/health",
                Answer::new(
                    "200 OK\r\nX-Smix-Device: 00000000-0000-4000-8000-0000000007B2",
                    r#"{"ok":true}"#,
                ),
            )],
            Answer::new("200 OK", r#"{"ok":true}"#),
        );
        let answer = app_on(kind, id, port).driver().hide_keyboard().await;
        let adb = std::fs::read_to_string(asked_adb).expect("the stand-in's record");
        // `version` is the check that an adb found for the first time runs
        let adb: Vec<&str> = adb.lines().filter(|l| *l != "version").collect();
        match platform {
            Platform::Ios => {
                let Err(why) = answer else {
                    panic!("{name}: a port that reaches another device was driven");
                };
                let why = why.to_string();
                assert!(
                    why.contains(&format!(
                        "port {port} reaches {ANOTHER}, and the command named {id}"
                    )),
                    "{name}: refused for something else: {why}"
                );
                assert_eq!(asked.methods(), ["GET /health"], "{name}");
                assert!(adb.is_empty(), "{name}: adb was asked {adb:?}");
            }
            Platform::Android => {
                if let Err(why) = answer {
                    panic!("{name}: refused: {why}");
                }
                assert_eq!(asked.methods(), [ACTION], "{name}");
                assert_eq!(adb, ["forward --list"], "{name}: what adb was asked");
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 4);
}

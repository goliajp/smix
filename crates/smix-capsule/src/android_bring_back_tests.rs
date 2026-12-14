//! A device whose package service is not there yet is said to be still
//! starting when the runner brings an app forward, not to have an app
//! without a launcher. It runs again as its own process: the adb it asks
//! is resolved once per process, from `ANDROID_HOME`.

use super::{Unsettled, start_app};
use crate::app_unsettled::AppUnsettled;

const CASE: &str = "SMIX_TEST_BRING_BACK_STARTING";
const NAME: &str =
    "android_bring_back::tests::an_app_on_a_device_still_starting_is_not_said_to_lack_a_launcher";

#[test]
fn an_app_on_a_device_still_starting_is_not_said_to_lack_a_launcher() {
    if std::env::var_os(CASE).is_some() {
        // the port is not dialed: the lookup ends it before any runner call
        let said = match start_app("emulator-6620", 1, "example.app", false) {
            Err(Unsettled::App(AppUnsettled::Starting(e))) => e.to_string(),
            other => panic!("not a device still starting: {other:?}"),
        };
        assert_eq!(
            said,
            "emulator-6620 has not finished starting, so how example.app is started could \
             not be read: `cmd package resolve-activity --brief -c \
             android.intent.category.LAUNCHER example.app` answered exit 20 with \"cmd: \
             Can't find service: package\"; `dumpsys user` answered \"Can't find service: \
             user\"; `dumpsys package example.app` answered \"Can't find service: package\". \
             These answers come from a device still booting or from one whose system is \
             restarting; which of the two was not read. Run the command again once it has \
             booted; `smix sim boot --device emulator-6620` waits for an \
             emulator adb lists"
        );
        return;
    }
    let sdk = tempfile::tempdir().expect("tempdir");
    let tools = sdk.path().join("platform-tools");
    std::fs::create_dir(&tools).expect("the temp dir is writable");
    let script = "#!/bin/sh\n\
        [ \"$1 $2 $3\" = '-s emulator-6620 shell' ] || exit 90\n\
        shift 3\n\
        case \"$*\" in\n\
        'pm list packages example.app') echo 'package:example.app';;\n\
        'cmd package resolve-activity'*) echo \"cmd: Can't find service: package\" >&2; exit 20;;\n\
        'dumpsys user') echo \"Can't find service: user\" >&2;;\n\
        'dumpsys package example.app') echo \"Can't find service: package\" >&2;;\n\
        *) exit 91;;\n\
        esac\n";
    // a child writes it: a file this process holds open for writing would be
    // held, until its exec, by a child another test's thread forks meanwhile
    let adb = tools.join("adb");
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&adb)
        .arg(script)
        .status()
        .expect("sh runs");
    assert!(wrote.success(), "{wrote}");
    let out = std::process::Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", NAME])
        .env("ANDROID_HOME", sdk.path())
        // nothing listens on port 1: the machine's adb server is not asked
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env_remove("ANDROID_SDK_ROOT")
        .env(CASE, "1")
        .output()
        .expect("the test binary runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}");
    // the run that asked: not a filter that matched nothing
    assert!(said.contains("1 passed"), "{said}");
}

//! The synchronous lookup, which runs the adb `adb_path` resolves, reads
//! a device still starting the way the client's lookup does. It runs again
//! as its own process: `adb_path` is resolved once per process, from
//! `ANDROID_HOME` set before the first call.

use super::{Launcher, Reading, lookup_launcher};

const CASE: &str = "SMIX_TEST_SYNC_LAUNCHER_LOOKUP";
const NAME: &str =
    "launcher_lookup::sync_tests::the_synchronous_lookup_says_a_device_still_starting";

#[test]
fn the_synchronous_lookup_says_a_device_still_starting() {
    if std::env::var_os(CASE).is_some() {
        // a non-zero exit with stderr, and stderr beside an exit 0: both are
        // read through `shell_said`
        assert_eq!(
            lookup_launcher("emulator-6620", "example.app").expect("adb answered"),
            Launcher::NotStarted(vec![
                Reading {
                    query: "cmd package resolve-activity --brief -c \
                            android.intent.category.LAUNCHER example.app"
                        .into(),
                    answer: "exit 20 with \"cmd: Can't find service: package\"".into(),
                },
                Reading {
                    query: "dumpsys user".into(),
                    answer: "\"Can't find service: user\"".into(),
                },
                Reading {
                    query: "dumpsys package example.app".into(),
                    answer: "\"Can't find service: package\"".into(),
                },
            ])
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

//! A run whose steps all passed and whose `setEnvironment` setting could not
//! be put back fails with the cause of the setting not put back, judged
//! from the type of the step that gave up.
//!
//! The device is a script standing in for `adb`, holding one font scale
//! (1.0 to begin with). Each row sets it to 1.15, which works, and makes
//! putting 1.0 back fail one way.
//!
//! Its own test binary with one test: it sets `SMIX_MACHINE_DIR`, where the
//! values from before are kept, which other tests in a shared binary would
//! read.

#[allow(
    dead_code,
    reason = "the mock is shared with a test binary that reads fields this one does not"
)]
#[path = "it/silent_app.rs"]
mod silent_app;

use silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, parse_flow_file};
use smix_sdk::Cause;
use std::path::{Path, PathBuf};

/// What the `adb` the run is given is once the scale was set to 1.15.
#[derive(Clone, Copy)]
enum AdbAfterSet {
    /// The same script.
    Script,
    /// No `adb` can be had.
    NotHad,
    /// A path where no program is.
    NotThere,
}

struct Row {
    name: &'static str,
    /// Runs when 1.0 is put back.
    on_restore: &'static str,
    /// Runs when the scale is read once 1.0 was put back.
    on_get_after_restore: &'static str,
    adb: AdbAfterSet,
    cause: Cause,
}

const ROWS: [Row; 6] = [
    Row {
        name: "the put-back command exited in failure",
        on_restore: "echo 'Error: denied' >&2; exit 1",
        on_get_after_restore: "cat value",
        adb: AdbAfterSet::Script,
        cause: Cause::Unknown,
    },
    Row {
        name: "the device reads back the value it was set to",
        on_restore: "true",
        on_get_after_restore: "cat value",
        adb: AdbAfterSet::Script,
        cause: Cause::Device,
    },
    Row {
        name: "the read after the put-back answers no value",
        on_restore: "echo 1.0 > value",
        on_get_after_restore: "echo null",
        adb: AdbAfterSet::Script,
        cause: Cause::Smix,
    },
    Row {
        name: "the read after the put-back exited in failure",
        on_restore: "echo 1.0 > value",
        on_get_after_restore: "exit 1",
        adb: AdbAfterSet::Script,
        cause: Cause::Unknown,
    },
    Row {
        name: "no adb could be had to put it back",
        on_restore: "echo 1.0 > value",
        on_get_after_restore: "cat value",
        adb: AdbAfterSet::NotHad,
        cause: Cause::Host,
    },
    Row {
        name: "the adb to put it back could not be started",
        on_restore: "echo 1.0 > value",
        on_get_after_restore: "cat value",
        adb: AdbAfterSet::NotThere,
        cause: Cause::Host,
    },
];

/// The `adb` of `row` in `dir`: `set` exists once the scale was read as
/// 1.15, which is after the set and before anything is put back.
fn device(
    dir: &Path,
    row: &Row,
) -> impl Fn() -> Result<std::process::Command, String> + Send + Sync + 'static {
    std::fs::write(dir.join("value"), "1.0\n").expect("the scale before");
    let script = dir.join("adb");
    let body = format!(
        "cd '{}' || exit 70\ncase \"$*\" in\n  \
         *'settings put system font_scale 1.15') echo 1.15 > value ;;\n  \
         *'settings put system font_scale 1.0') touch restored; {} ;;\n  \
         *'settings get system font_scale') \
         if [ -e restored ]; then {}; else cat value; if grep -q 1.15 value; then touch set; fi; fi ;;\n  \
         *) exit 64 ;;\nesac\n",
        dir.display(),
        row.on_restore,
        row.on_get_after_restore,
    );
    std::fs::write(&script, body).expect("write the script");
    let set: PathBuf = dir.join("set");
    let missing = dir.join("no-adb-here");
    let after_set = row.adb;
    move || {
        let program = match (after_set, set.exists()) {
            (AdbAfterSet::NotHad, true) => return Err("no adb on this machine".into()),
            (AdbAfterSet::NotThere, true) => std::process::Command::new(&missing),
            (AdbAfterSet::Script, _) | (AdbAfterSet::NotHad | AdbAfterSet::NotThere, false) => {
                let mut c = std::process::Command::new("sh");
                c.arg(&script);
                c
            }
        };
        Ok(program)
    }
}

async fn drive(row: &Row, serial: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(
        &path,
        "appId: com.t.p\n---\n- setEnvironment:\n    textSize: extraLarge\n",
    )
    .expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let app = SilentMockApp::default();
    let mut adapter = Adapter::new(&app, dir.path().to_path_buf())
        .with_device_id(serial)
        .with_settings_adb(device(dir.path(), row));
    let failure = match adapter.run(&flow).await {
        Err(RunError::Sdk(failure)) => failure,
        Err(other) => panic!(
            "{}: the run failed with no structured failure: {other}",
            row.name
        ),
        Ok(_) => panic!(
            "{}: the setting was not put back and the run passed",
            row.name
        ),
    };
    // the script hears the put-back only where the adb after the set is it
    let asked = match row.adb {
        AdbAfterSet::Script => dir.path().join("restored").exists(),
        AdbAfterSet::NotHad | AdbAfterSet::NotThere => dir.path().join("set").exists(),
    };
    assert!(
        asked,
        "{}: putting the scale back was never asked: {}",
        row.name, failure.message
    );
    assert!(
        failure.message.contains("not put back"),
        "{}: {}",
        row.name,
        failure.message
    );
    assert_eq!(
        failure.cause, row.cause,
        "{}: {}",
        row.name, failure.message
    );
}

#[tokio::test]
async fn a_setting_not_put_back_says_whose_it_is() {
    let machine = tempfile::tempdir().expect("machine dir");
    // SAFETY: the only test of this binary, and it sets this before
    // anything reads the environment
    unsafe { std::env::set_var("SMIX_MACHINE_DIR", machine.path()) };
    let mut driven = 0;
    for (n, row) in ROWS.iter().enumerate() {
        drive(row, &format!("emulator-{}", 6600 + 2 * n)).await;
        driven += 1;
    }
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 6);
}

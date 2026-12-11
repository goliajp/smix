//! `cleanup --owner` that could not stop an emulator or remove a route its
//! task left says whose failure the first close that did not happen is,
//! from the error's type, as `cleanup --orphans` does.
//!
//! A row a newer smix wrote is not among them: `cleanup --owner` takes only
//! the rows this smix can name, so that failure is reached by `--orphans`.

use super::close_cleanup_drive::{Left, Row, drive};

const OWNER: &str = "close-task";

const ROWS: &[Row] = &[
    Row {
        name: "an emulator adb refused to kill",
        left: Left::Booted,
        adb: Some("'-s emulator-5998 emu kill') echo 'KO: denied' >&2; exit 1;;"),
        cause: "unknown",
        said: "adb -s emulator-5998 emu kill failed: KO: denied",
    },
    Row {
        name: "an inventory adb could not be started for before the kill",
        left: Left::Booted,
        adb: None,
        cause: "host",
        said: "whether emulator-5998 is running is unknown: could not run `adb devices`: adb at {adb} (from $ANDROID_HOME) could not be started: Permission denied \
               (os error 13)",
    },
    Row {
        name: "an inventory smix could not read before the kill",
        left: Left::Booted,
        adb: Some("devices) echo 'nothing like a list';;"),
        cause: "smix",
        said: "whether emulator-5998 is running is unknown: adb devices returned malformed output: \
               adb inventory is missing its device list header",
    },
    Row {
        name: "an inventory adb exited in failure for before the kill",
        left: Left::Booted,
        adb: Some("devices) echo 'adb: daemon not running' >&2; exit 1;;"),
        cause: "unknown",
        said: "whether emulator-5998 is running is unknown: `adb devices` exited exit status: 1: \
               adb: daemon not running",
    },
    Row {
        name: "a route adb refused to remove",
        left: Left::BootedWithRoute,
        adb: Some(
            "'-s emulator-5998 reverse --remove tcp:8081') \
             echo \"error: listener 'tcp:8081' not found\" >&2; exit 1;;",
        ),
        cause: "unknown",
        said: "adb -s emulator-5998 reverse --remove tcp:8081 failed: error: listener 'tcp:8081' not found",
    },
];

#[test]
fn a_close_cleanup_owner_could_not_finish_says_whose_it_is() {
    let message = format!(
        "{OWNER}: 1 resource(s) could not be closed; each is said on stderr (what stopped \
         each close is not read into this object)"
    );
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in ROWS {
        let args = ["cleanup", "--owner", OWNER];
        wrong.extend(drive(row, &args, ("message", &message)));
        driven += 1;
    }
    assert_eq!((driven, ROWS.len()), (5, 5));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

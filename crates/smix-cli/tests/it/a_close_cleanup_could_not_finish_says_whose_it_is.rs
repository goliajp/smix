//! `cleanup --orphans` that could not put a setting back, could not stop
//! an emulator, could not close a ledger row a newer smix wrote, or could
//! not tell whether a device runs says whose failure the first of them is,
//! from the error's type.

use super::close_cleanup_drive::{Left, Row, drive};

const ROWS: &[Row] = &[
    Row {
        name: "a setting adb refused to set",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') \
             echo 'cmd: Failure calling service uimode' >&2; exit 1;;",
        ),
        cause: "unknown",
        said: "appearance not put back to \"no\": `cmd uimode night no` answered cmd: Failure calling service uimode",
    },
    Row {
        name: "a setting the device reads back as another value",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') ;;\n\
             '-s emulator-5998 shell cmd uimode night') echo 'Night mode: yes';;",
        ),
        cause: "device",
        said: "appearance not put back to \"no\": appearance was set to \"no\" and reads back \"yes\"",
    },
    Row {
        name: "a setting whose read-back answer smix could not read",
        left: Left::Setting("appearance", "no"),
        adb: Some(
            "'-s emulator-5998 shell cmd uimode night no') ;;\n\
             '-s emulator-5998 shell cmd uimode night') echo 'nothing like a mode';;",
        ),
        cause: "smix",
        said: "appearance not put back to \"no\": appearance was set to \"no\" and could not be read back: appearance: could not read \"nothing like a mode\"",
    },
    Row {
        name: "a setting this smix has no command for",
        left: Left::Setting("made-up-setting", "x"),
        adb: Some(""),
        cause: "host",
        said: "made-up-setting not put back to \"x\": unknown Android environment setting \"made-up-setting\"",
    },
    Row {
        name: "the emulator list when adb cannot be started",
        left: Left::Setting("appearance", "no"),
        adb: None,
        cause: "host",
        said: "could not put back emulator-5998's settings: whether emulator-5998 is running was \
               not read: adb could not list its devices: adb at {adb} (from $ANDROID_HOME) could \
               not be started: Permission denied (os error 13)",
    },
    Row {
        name: "the emulator list adb exited in failure for",
        left: Left::Setting("appearance", "no"),
        adb: Some("'devices -l') echo 'adb: daemon not running' >&2; exit 1;;"),
        cause: "unknown",
        said: "could not put back emulator-5998's settings: whether emulator-5998 is running was \
               not read: adb could not list its devices: adb devices -l exited 1: adb: daemon not running",
    },
    Row {
        name: "an emulator adb refused to kill",
        left: Left::Booted,
        adb: Some("'-s emulator-5998 emu kill') echo 'KO: denied' >&2; exit 1;;"),
        cause: "unknown",
        said: "adb -s emulator-5998 emu kill failed: KO: denied",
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
    Row {
        name: "a ledger row a newer smix wrote",
        left: Left::BootedWithFutureRow,
        adb: Some(""),
        cause: "host",
        said: "a ledger row of kind `somethingFromTheFuture` was written by a newer smix than \
               this one; it cannot be closed from here, so this teardown is incomplete",
    },
];

#[test]
fn a_close_cleanup_could_not_finish_says_whose_it_is() {
    let mut driven = 0;
    let mut wrong = Vec::new();
    // the orphans' answer is a change that was not made: its words are `why`
    let why = "1 thing(s) could not be closed or put back; each is said above";
    for row in ROWS {
        wrong.extend(drive(row, &["cleanup", "--orphans"], ("why", why)));
        driven += 1;
    }
    assert_eq!((driven, ROWS.len()), (11, 11));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

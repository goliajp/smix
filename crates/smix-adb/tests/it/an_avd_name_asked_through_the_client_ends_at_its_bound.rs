//! `AdbClient::avd_name` ends at `AVD_NAME_BOUND` when the emulator's
//! console never answers `emu avd name`, and says which serial and which
//! question.

use smix_adb::{AVD_NAME_BOUND, AdbClient, AdbError};
use std::process::Command;
use std::time::{Duration, Instant};

const SERIAL: &str = "emulator-5986";

/// An adb that names `answering`'s AVD and never answers for SERIAL.
fn stand_in_adb(dir: &std::path::Path) -> String {
    let path = dir.join("adb");
    let script = "#!/bin/sh\n\
         case \"$*\" in\n\
         *'-s emulator-5988 emu avd name'*) echo sim-answering; echo OK; exit 0;;\n\
         *'emu avd name'*) exec sleep 60;;\n\
         esac\n\
         exit 1\n";
    // Write in a child so parallel test forks cannot inherit a writer.
    let wrote = Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&path)
        .arg(script)
        .status()
        .expect("the shell can write the stand-in");
    assert!(wrote.success(), "writing the stand-in: {wrote}");
    path.display().to_string()
}

// red when `avd_name` drops its timeout: the stand-in sleeps a minute
#[tokio::test]
async fn a_console_that_never_answers_is_said_so_at_the_bound() {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let adb = AdbClient::with_binary(stand_in_adb(dir.path()));
    let began = Instant::now();
    let err = adb
        .avd_name(SERIAL)
        .await
        .expect_err("a console that never answers names no AVD");
    let took = began.elapsed();
    match err {
        AdbError::TimedOut {
            subcommand,
            serial,
            after,
        } => {
            assert_eq!(subcommand, "emu avd name");
            assert_eq!(serial.as_deref(), Some(SERIAL));
            assert_eq!(after, AVD_NAME_BOUND);
        }
        other => panic!("not a timeout: {other}"),
    }
    assert!(took >= AVD_NAME_BOUND, "took {took:?}");
    assert!(
        took < AVD_NAME_BOUND + Duration::from_secs(3),
        "took {took:?}, past {AVD_NAME_BOUND:?}"
    );
}

#[tokio::test]
async fn a_console_that_answers_names_its_avd() {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let adb = AdbClient::with_binary(stand_in_adb(dir.path()));
    assert_eq!(
        adb.avd_name("emulator-5988").await.expect("it answers"),
        "sim-answering"
    );
}

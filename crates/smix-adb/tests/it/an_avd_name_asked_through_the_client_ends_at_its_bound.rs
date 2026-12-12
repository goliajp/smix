//! `AdbClient::avd_name` ends at `AVD_NAME_BOUND` when the emulator's
//! console never answers `emu avd name`, and says which serial and which
//! question.

use smix_adb::{AVD_NAME_BOUND, AdbClient, AdbError};
use std::time::{Duration, Instant};

const SERIAL: &str = "emulator-5986";

/// An adb that names `answering`'s AVD and never answers for SERIAL.
fn stand_in_adb(dir: &std::path::Path) -> String {
    let path = dir.join("adb");
    std::fs::write(
        &path,
        "#!/bin/sh\n\
         case \"$*\" in\n\
         *'-s emulator-5988 emu avd name'*) echo sim-answering; echo OK; exit 0;;\n\
         *'emu avd name'*) exec sleep 60;;\n\
         esac\n\
         exit 1\n",
    )
    .expect("the temp dir is writable");
    let mut perm = std::fs::metadata(&path)
        .expect("just written")
        .permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&path, perm).expect("the temp dir is writable");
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

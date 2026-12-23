//! `pidof <app>` lists no process while the app still runs under another
//! name of its package; the process list names it.
#![cfg(unix)]

use smix_adb::AdbClient;

const APP: &str = "dev.smix.fixture";

/// An adb whose shell answers `pidof` with nothing and `ps` with `ps`.
fn adb_answering(ps: &str) -> (tempfile::TempDir, AdbClient) {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    let script = format!(
        "#!/bin/sh\n[ \"$*\" = version ] && exit 0\n\
         [ \"$1\" = -s ] && [ \"$2\" = handset ] && [ \"$3\" = shell ] || exit 90\n\
         shift 3\ncase \"$*\" in\n\
         \"pidof '{APP}'\") exit 1 ;;\n\
         'ps -A -o NAME') printf '%s' '{ps}' ;;\n\
         'ps -o USER= -p 4773') echo u10_a187 ;;\n\
         *) exit 91 ;;\nesac\n"
    );
    // a child writes it: a file this process opens for writing is also held
    // open, until its exec, by any child another test's thread forks
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&adb)
        .arg(&script)
        .status()
        .unwrap();
    assert!(wrote.success(), "{wrote}");
    let client = AdbClient::with_binary(adb.to_str().unwrap());
    (dir, client)
}

#[tokio::test]
async fn no_pid_under_its_name_and_a_push_process_listed_gives_that_name() {
    let (_dir, adb) = adb_answering("NAME\ninit\ndev.smix.fixture:push\ncom.android.phone\n");
    assert_eq!(adb.pidof("handset", APP).await.unwrap(), Ok(vec![]));
    assert_eq!(
        adb.processes_named("handset", &format!("{APP}:"))
            .await
            .unwrap(),
        ["dev.smix.fixture:push"]
    );
}

#[tokio::test]
async fn a_process_list_without_its_header_is_not_an_empty_one() {
    let (_dir, adb) = adb_answering("bad -o NAME\n");
    assert!(
        adb.processes_named("handset", &format!("{APP}:"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_process_user_is_read_from_its_uid_name() {
    let (_dir, adb) = adb_answering("NAME\n");
    assert_eq!(adb.user_of("handset", 4773).await.unwrap(), Some(10));
}

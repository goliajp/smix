
use super::{LeaseDir, ProcIdentity, proc_row};

#[test]
fn a_process_that_could_not_be_identified_has_no_row() {
    let unread = proc_row(4242, Err(crate::procinfo::ProcUnreadable("ps: EIO".into())));
    assert!(
        unread
            .as_ref()
            .is_err_and(|e| e.contains("4242") && e.contains("ps: EIO")),
        "expected Err naming the pid and the reason, got {unread:?}"
    );
    let gone = proc_row(4242, Ok(None));
    assert!(
        gone.as_ref()
            .is_err_and(|e| e.contains("exited before it could be recorded")),
        "expected Err for a process already gone, got {gone:?}"
    );
    let me = ProcIdentity {
        pid: 1,
        started_at: "x".into(),
        cmd: "c".into(),
    };
    assert_eq!(proc_row(1, Ok(Some(me.clone()))), Ok(me));
}

#[test]
fn a_ledger_directory_that_is_a_file_is_an_error() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let file = tmp.path().join("leases");
    std::fs::write(&file, b"not a directory").expect("write");
    let ids = LeaseDir::at(&file).device_ids();
    assert!(
        ids.as_ref()
            .is_err_and(|e| e.to_string().contains(&file.display().to_string())),
        "expected Err naming {}, got {ids:?}",
        file.display()
    );
}

#[test]
fn a_ledger_directory_not_made_yet_holds_nothing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let ids = LeaseDir::at(tmp.path().join("not-yet")).device_ids();
    assert!(matches!(&ids, Ok(v) if v.is_empty()), "{ids:?}");
    std::fs::write(tmp.path().join("UDID-A.json"), b"{}").expect("write");
    std::fs::write(tmp.path().join("vanished.jsonl"), b"").expect("write");
    assert_eq!(
        LeaseDir::at(tmp.path()).device_ids().expect("listed"),
        vec!["UDID-A".to_string()]
    );
}

// a name that is not UTF-8 can be made on Linux; APFS refuses to create one
#[cfg(target_os = "linux")]
#[test]
fn an_entry_whose_name_cannot_be_read_is_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = tempfile::tempdir().expect("tempdir");
    let name = std::ffi::OsStr::from_bytes(b"emulator-\xff.json");
    std::fs::write(tmp.path().join(name), b"{}").expect("write");
    let ids = LeaseDir::at(tmp.path()).device_ids();
    assert!(
        ids.is_err(),
        "expected Err for a name that is not UTF-8, got {ids:?}"
    );
}

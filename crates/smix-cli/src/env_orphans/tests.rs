use super::*;

#[test]
fn settings_are_put_back_only_when_the_holder_is_known_to_be_gone() {
    let probe = |alive| {
        Ok(HolderProbe {
            pid_exists: alive,
            identity_matches: alive,
        })
    };
    match restore_verdict(Err(ProcUnreadable("read /proc/7/stat: EIO".into())), true) {
        Restore::Unverifiable(why) => assert!(why.contains("EIO"), "{why}"),
        other => panic!("a holder that could not be read was judged {other:?}"),
    }
    assert_eq!(restore_verdict(probe(false), true), Restore::PutBack);
    assert_eq!(restore_verdict(probe(true), true), Restore::Leave);
    assert_eq!(
        restore_verdict(probe(false), false),
        Restore::Leave,
        "it is off"
    );
}

/// The settings of an emulator adb does not list are kept, and why it is not
/// asked is what the process table said.
#[test]
fn an_unlisted_emulator_is_said_to_be_off_only_when_its_process_is_gone() {
    use crate::running_devices::Running;
    const SERIAL: &str = "emulator-6692";
    let dir = tempfile::tempdir().expect("a directory");
    let leases = LeaseDir::at(dir.path());
    smix_lease::store::record_boot(&leases, SERIAL, true).expect("a ledger");
    let mut lease = smix_lease::store::read(&leases, SERIAL)
        .expect("read")
        .expect("a ledger");
    // the run that changed them has ended
    lease.holder.started_at = "Thu Jan  1 00:00:00 1970".into();
    let kept = |process_on: fn(&str) -> Result<Option<smix_adb::EmulatorProcess>, String>| {
        let running = Running::nothing_listed(process_on);
        put_back(&running, &leases, &lease, SERIAL, Vec::new(), true).expect("it is kept")
    };
    let (what, why, cause) = kept(|_| Err("no table".into()));
    assert!(matches!(what, Kept::RunningUnread), "{why}");
    assert!(why.contains("no table"), "{why}");
    assert_eq!(cause, Some(Cause::Host));
    let (what, why, _) = kept(|_| {
        Ok(Some(smix_adb::EmulatorProcess {
            pid: 7,
            avd: "phone".into(),
            port: None,
        }))
    });
    assert!(matches!(what, Kept::NotAnswering), "{why}");
    let (what, why, _) = kept(|_| Ok(None));
    assert!(matches!(what, Kept::NotRunning), "{why}");
}

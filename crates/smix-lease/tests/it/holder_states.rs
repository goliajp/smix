//! A holder is one of five things, and "the process table could not
//! answer" is one of them. It used to read as "exited", and a teardown
//! then ended a run it could not see.

use smix_lease::holder::{
    self, Caller, HolderProbe, HolderState, HolderUnreadable, Refusal, UnreadDevice,
    foreign_holder, may_end, state_from, state_of,
};
use smix_lease::procinfo::ProcUnreadable;
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, ProcIdentity};

const SERIAL: &str = "emulator-6590";

fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    // read it once it is `sleep`: between fork and exec the child's
    // command line is still this test binary's
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let identity = loop {
        // a look that began before the deadline still counts
        let looked = std::time::Instant::now();
        let id = holder::identify_checked(child.id())
            .expect("the table answers")
            .expect("the stranger is alive");
        if id.cmd.contains("sleep") || looked > deadline {
            break id;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    (child, identity)
}

fn end(mut child: std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn lease_for(dir: &LeaseDir, holder: ProcIdentity) {
    let now = smix_lease::store::now_rfc3339();
    smix_lease::store::write(
        dir,
        &Lease {
            device_id: SERIAL.to_string(),
            holder,
            acquired_at: now.clone(),
            heartbeat_at: now,
            resources: Vec::new(),
        },
    )
    .expect("write lease");
}

#[test]
fn a_holder_the_table_could_not_answer_for_is_unverifiable() {
    let recorded = ProcIdentity {
        pid: 4242,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "smix run".into(),
    };
    let state = state_from(
        Err(ProcUnreadable("sysctl failed: EPERM".into())),
        &recorded,
        |_| Ok(false),
    );
    assert_eq!(
        state,
        HolderState::Unverifiable("sysctl failed: EPERM".into())
    );

    let alive = HolderProbe {
        pid_exists: true,
        identity_matches: true,
    };
    let state = state_from(Ok(alive), &recorded, |_| {
        Err(ProcUnreadable("parent unreadable".into()))
    });
    assert!(
        matches!(&state, HolderState::Unverifiable(why) if why.contains("parent unreadable")),
        "an ancestry that cannot be walked is not an answer either: {state:?}"
    );
}

#[test]
fn exited_reused_ours_and_foreign_are_told_apart() {
    let (child, stranger) = a_live_stranger();
    assert_eq!(state_of(&stranger), HolderState::Foreign(stranger.clone()));

    let mut reused = stranger.clone();
    reused.started_at = "Thu Jan  1 00:00:00 1970".into();
    assert_eq!(state_of(&reused), HolderState::PidReused);

    end(child);
    assert_eq!(state_of(&stranger), HolderState::Exited);

    assert_eq!(
        state_of(&smix_lease::store::identify_self()),
        HolderState::Ours
    );
}

#[test]
fn a_ledger_that_is_not_json_is_unreadable_and_names_the_device_and_the_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let path = dir.path().join(format!("{SERIAL}.json"));
    std::fs::write(&path, "{not json").expect("write");

    let read = foreign_holder(&leases, SERIAL);
    let Err(unreadable) = read else {
        panic!("expected the holder to be unreadable, got {read:?}");
    };
    assert_eq!(unreadable.device, UnreadDevice::Id(SERIAL.into()));
    assert_eq!(unreadable.ledger.as_deref(), Some(path.as_path()));
    let text = unreadable.refusal("runner down");
    for needle in [
        SERIAL,
        "smix status --device",
        &format!("cat {}", path.display()),
        "--take-over",
    ] {
        assert!(text.contains(needle), "{needle:?} missing from: {text}");
    }
}

#[test]
fn no_ledger_is_nobody_and_a_live_stranger_is_somebody() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    assert_eq!(foreign_holder(&leases, SERIAL), Ok(None));

    let (child, stranger) = a_live_stranger();
    lease_for(&leases, stranger.clone());
    let read = foreign_holder(&leases, SERIAL);
    end(child);
    assert_eq!(read, Ok(Some(stranger)));
}

#[test]
fn take_over_replaces_a_holder_that_was_read_and_never_one_that_was_not() {
    let unreadable = HolderUnreadable {
        device: SERIAL.into(),
        why: "the ledger is not JSON".into(),
        ledger: None,
        pid: Some(4242),
    };
    for take_over in [false, true] {
        let verdict = may_end(Err(unreadable.clone()), take_over);
        assert_eq!(
            verdict,
            Err(Refusal::Unreadable(unreadable.clone())),
            "expected refusal with take_over={take_over}, got {verdict:?}"
        );
    }
    assert!(
        unreadable
            .refusal("runner down")
            .contains("ps -o pid,lstart,command -p 4242")
    );

    let stranger = ProcIdentity {
        pid: 4243,
        started_at: "x".into(),
        cmd: "smix run".into(),
    };
    assert_eq!(
        may_end(Ok(Some(stranger.clone())), false),
        Err(Refusal::Foreign(stranger.clone()))
    );
    assert_eq!(may_end(Ok(Some(stranger)), true), Ok(()));
    assert_eq!(may_end(Ok(None), false), Ok(()));
}

#[test]
fn a_session_told_that_the_holder_could_not_be_read_is_not_told_of_taking_over() {
    let unreadable = HolderUnreadable {
        device: SERIAL.into(),
        why: "the ledger is not JSON".into(),
        ledger: None,
        pid: None,
    };
    let to_a_person = unreadable.refusal_to(Caller::Person, "`runner up`");
    assert_eq!(unreadable.refusal("`runner up`"), to_a_person);
    assert!(to_a_person.contains("nothing was ended, and `--take-over` does not"));
    let to_a_session = unreadable.refusal_to(Caller::Session, "`runner up`");
    assert!(
        to_a_session.contains("nothing was ended. Check by hand: "),
        "{to_a_session}"
    );
}

/// The sentence says whose holder it is about; the command takes an id, so a
/// port with no ledger to name leaves `smix status` alone.
// red when the words for the device are put after `--device`
#[test]
fn the_advice_names_a_device_only_by_its_id() {
    let behind = |ledger: Option<&str>| HolderUnreadable {
        device: UnreadDevice::BehindPort {
            port: 22095,
            ledger: ledger.map(str::to_string),
        },
        why: "the ledger is not JSON".into(),
        ledger: ledger.map(|id| format!("/a machine/leases/{id}.json").into()),
        pid: None,
    };
    let known = behind(Some(SERIAL)).refusal("`runner down`");
    for part in [
        format!("cannot tell who holds the device behind port 22095 (ledger {SERIAL}) — "),
        format!(
            "Check by hand: `smix status --device {SERIAL}`, \
             `cat '/a machine/leases/{SERIAL}.json'`."
        ),
    ] {
        assert!(known.contains(&part), "{part}\n{known}");
    }
    let only_a_port = behind(None).refusal("`runner down`");
    assert!(
        only_a_port.contains("cannot tell who holds the device behind port 22095 — ")
            && only_a_port.ends_with("Check by hand: `smix status`."),
        "{only_a_port}"
    );
}

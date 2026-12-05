use super::*;
use smix_lease::{CleanupAction, Contention, ProcIdentity, StaleReason};

fn ident(pid: u32) -> ProcIdentity {
    ProcIdentity {
        pid,
        started_at: "Thu Aug  6 10:00:00 2026".into(),
        cmd: "smix run hello.yaml".into(),
    }
}

fn disagreement() -> LedgerDivergence {
    LedgerDivergence::Disagrees {
        device_id: "5D087114".into(),
        detail: "holder: machine says pid 70842, the tree says pid 47495".into(),
    }
}

#[test]
fn a_disagreement_says_when_the_tree_was_written_and_not_that_it_still_is() {
    // A frozen book always disagrees with a live one. The note said
    // "Something still writes there" about a file last touched on
    // 2026-08-11, and a release review took it at its word.
    let msg = divergence_note(
        &disagreement(),
        "/home/u/repo/.smix/leases",
        Path::new("/home/u/repo/.smix/leases")
            .ancestors()
            .nth(2)
            .expect("a book two levels under its tree"),
        "/home/u/.local/share/smix/leases",
        Some("2026-08-11 22:21:54 +09:00"),
    );
    assert!(!msg.contains("still writes"), "{msg}");
    assert!(
        msg.contains("last written 2026-08-11 22:21:54 +09:00"),
        "{msg}"
    );
    assert!(
        msg.contains("answers from /home/u/.local/share/smix/leases alone"),
        "{msg}"
    );
}

#[test]
fn a_disagreement_whose_file_has_no_time_says_so() {
    let msg = divergence_note(
        &disagreement(),
        "/home/u/repo/.smix/leases",
        Path::new("/home/u/repo/.smix/leases")
            .ancestors()
            .nth(2)
            .expect("a book two levels under its tree"),
        "/home/u/.local/share/smix/leases",
        None,
    );
    assert!(
        msg.contains("When it was last written could not be read"),
        "{msg}"
    );
}

#[test]
fn a_live_holder_is_held_by_for_a_script() {
    let v = held_by_json(&Admission::Denied(Contention {
        holder: ident(4242),
        acquired_at: "2026-08-06T10:00:00Z".into(),
        holder_alive: true,
    }));
    assert_eq!(v["pid"], 4242);
    assert_eq!(v["alive"], true);
    assert!(
        v["cmd"]
            .as_str()
            .is_some_and(|c| c.contains("smix run hello.yaml"))
    );
}

/// Its launcher exited and what it started still runs: a new claim is
/// refused, so a script must see the device as held.
#[test]
fn a_device_whose_launcher_exited_is_still_held_for_a_script() {
    let v = held_by_json(&Admission::Denied(Contention {
        holder: ident(4242),
        acquired_at: "2026-08-06T10:00:00Z".into(),
        holder_alive: false,
    }));
    assert_eq!(v["pid"], 4242);
    assert_eq!(v["alive"], false);
}

#[test]
fn a_free_device_is_held_by_nobody() {
    assert!(held_by_json(&Admission::Granted).is_null());
    assert!(held_by_json(&Admission::Adoptable).is_null());
}

#[test]
fn a_live_holder_is_named_not_just_reported_busy() {
    let msg = describe(
        "UDID-1",
        &Admission::Denied(Contention {
            holder: ident(4242),
            acquired_at: "2026-08-06T10:00:00Z".into(),
            holder_alive: true,
        }),
    );
    assert!(msg.contains("4242"), "the pid is what makes it actionable");
    assert!(msg.contains("smix run hello.yaml"));
}

#[test]
fn an_exited_launcher_says_what_is_still_running() {
    // Reporting this as "held by pid N" would send someone looking
    // for a process that is not there.
    let msg = describe(
        "UDID-1",
        &Admission::Denied(Contention {
            holder: ident(4242),
            acquired_at: "2026-08-06T10:00:00Z".into(),
            holder_alive: false,
        }),
    );
    assert!(msg.contains("has exited"));
    assert!(msg.contains("still running"));
}

#[test]
fn an_abandoned_device_says_why_and_how_much_is_owed() {
    let msg = describe(
        "UDID-1",
        &Admission::Reclaimable {
            cleanup: vec![CleanupAction::ShutdownSim {
                udid: "UDID-1".into(),
            }],
            reason: StaleReason::PidRecycled,
        },
    );
    assert!(msg.contains("pid was reused"));
    assert!(msg.contains("1 close"));
}

#[test]
fn a_free_device_says_so_plainly() {
    assert_eq!(describe("UDID-1", &Admission::Granted), "UDID-1: free");
}

/// Reconcile acts on the machine ledger alone, so while a tree's book says
/// something else about the device it must stop before reading it.
///
/// The device is an emulator serial, which resolves without asking simctl
/// or adb, and the ledgers are empty directories under the temp dir: were
/// the refusal gone, reconcile would find nothing to settle and answer 0.
#[test]
fn reconcile_stops_at_a_device_the_two_books_disagree_about() {
    let dir = std::env::temp_dir().join(format!("smix-reconcile-disagree-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let leases = LeaseDir::at(dir.join("machine"));
    let checkout = Some(CheckoutLedgers::at(dir.join("tree/.smix/leases")));
    let divergences = vec![LedgerDivergence::Disagrees {
        device_id: "emulator-5998".into(),
        detail: "holder: machine says pid 70842, the tree says pid 47495".into(),
    }];
    let code = reconcile(&leases, &divergences, &checkout, "emulator-5998".into());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code.ok(), Some(1), "reconcile went past a disagreement");
}

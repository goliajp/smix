use super::{Candidate, Processes, Record, Runner, Session, Unclear};
use crate::runner::{Unrecorded, decide_unrecorded};

const UDID: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";
const OTHER: &str = "FFC57DAE-4B26-4B0C-9FAD-4F5735C0C2B1";

/// The ledger's spelling of a made-up start.
fn text(started: i64) -> String {
    format!("second {started}")
}

fn process(pid: u32, parent: u32, started: i64, args: &[&str]) -> Candidate {
    Candidate {
        pid,
        parent,
        args: args.iter().map(|a| (*a).to_string()).collect(),
        started,
        started_at: text(started),
    }
}

fn session(pid: u32, started: i64) -> Candidate {
    let id = format!("platform=iOS Simulator,id={UDID}");
    process(
        pid,
        1,
        started,
        &["xcodebuild", "test", "-destination", &id],
    )
}

fn runner(port: u16, device: &str, started: i64) -> Runner {
    Runner {
        port,
        device_id: device.into(),
        app_pid: u32::from(port),
        started: Ok(started),
    }
}

fn record(port: u16, pid: u32, started: i64) -> Record {
    Record {
        port,
        pid,
        started_at: text(started),
    }
}

fn seen(runners: Vec<Runner>, candidates: Vec<Candidate>) -> Processes {
    Processes {
        runners,
        candidates,
        ..Processes::default()
    }
}

/// The session of the first runner.
fn first(seen: &Processes, records: Vec<Record>) -> Session {
    seen.session_of(&seen.runners[0], &Ok(records))
}

fn unclear(session: Session) -> Unclear {
    match session {
        Session::Unclear(unclear) => unclear,
        other => panic!("a session is told where it cannot be: {other:?}"),
    }
}

// red when the only session that names the device is taken for the port's
#[test]
fn a_runner_that_outlived_its_session_does_not_give_up_the_next_port_s() {
    // 22095's session is gone; then the same device got a runner on 22096
    let with_both = seen(
        vec![runner(22095, UDID, 20), runner(22096, UDID, 40)],
        vec![session(50, 30)],
    );
    for records in [Vec::new(), vec![record(22096, 50, 30)]] {
        let found = first(&with_both, records);
        assert_eq!(found, Session::NotFound);
        assert_eq!(decide_unrecorded(vec![found], true), Unrecorded::None);
    }
    // before its app listens, and with a record as the only other word of it
    let coming_up = seen(vec![runner(22095, UDID, 20)], vec![session(50, 30)]);
    assert_eq!(first(&coming_up, Vec::new()), Session::NotFound);
    // and 22096's own teardown still finds it
    let its_own = with_both.session_of(&with_both.runners[1], &Ok(vec![record(22096, 50, 30)]));
    assert_eq!(its_own, Session::Pid(50));
}

#[test]
fn a_session_older_than_the_runner_and_recorded_for_another_port_is_not_its_own() {
    let alone = |runners| seen(runners, vec![session(50, 10)]);
    for runners in [
        vec![runner(22095, UDID, 20)],
        vec![runner(22095, UDID, 20), runner(22096, UDID, 15)],
    ] {
        let found = first(&alone(runners), vec![record(22096, 50, 10)]);
        assert_eq!(found, Session::NotFound);
    }
    // the recorded pid has since gone to another process
    let reused = first(
        &alone(vec![runner(22095, UDID, 20)]),
        vec![record(22096, 50, 5)],
    );
    assert_eq!(reused, Session::Pid(50));
}

// red when a second runner of the device is not asked about
#[test]
fn a_session_no_record_names_is_not_told_apart_between_two_runners() {
    let two = seen(
        vec![runner(22095, UDID, 20), runner(22096, UDID, 25)],
        vec![session(50, 10)],
    );
    let left_open = unclear(first(&two, Vec::new()));
    assert_eq!(left_open.pids, [50]);
    assert!(left_open.why.contains("port 22096"), "{left_open}");
    assert_eq!(
        decide_unrecorded(vec![Session::Unclear(left_open.clone())], true),
        Unrecorded::Unclear(left_open)
    );
    // a record for this port says whose it is
    assert_eq!(first(&two, vec![record(22095, 50, 10)]), Session::Pid(50));
    // a runner of another device leaves nothing open
    let elsewhere = seen(
        vec![runner(22095, UDID, 20), runner(22096, OTHER, 25)],
        vec![session(50, 10)],
    );
    assert_eq!(first(&elsewhere, Vec::new()), Session::Pid(50));
}

// red when the start times that settle which runner a session drives are
// not asked of the device's runner on another port
#[test]
fn a_session_begun_after_the_other_port_s_app_is_this_port_s() {
    // 22096's app was up before the session began, so it is not 22096's
    let settled = seen(
        vec![runner(22095, UDID, 20), runner(22096, UDID, 8)],
        vec![session(50, 10)],
    );
    assert_eq!(first(&settled, Vec::new()), Session::Pid(50));
    // the other app's start not read leaves it open
    let mut unread = settled;
    unread.runners[1].started = Err("the start of pid 22096 was not read".into());
    let left_open = unclear(first(&unread, Vec::new()));
    assert_eq!(left_open.pids, [50]);
    assert!(left_open.why.contains("port 22096"), "{left_open}");
}

// red when what was not read is taken as "earlier" or "not recorded"
#[test]
fn what_was_not_read_leaves_the_only_session_unnamed() {
    let one = || seen(vec![runner(22095, UDID, 20)], vec![session(50, 10)]);
    assert_eq!(first(&one(), Vec::new()), Session::Pid(50));

    let mut no_app_start = one();
    no_app_start.runners[0].started = Err("the app's start was not read".into());
    let mut no_holder = one();
    no_holder.unread_holders = vec!["pid 7 was not read".into()];
    let mut no_candidate = one();
    no_candidate.unread_candidates = vec![(60, "pid 60 was not read".into())];
    for (of, pids, why) in [
        (&no_app_start, &[50][..], "the app's start was not read"),
        (&no_holder, &[50], "pid 7 was not read"),
        (&no_candidate, &[50, 60], "pid 60 was not read"),
    ] {
        let left_open = unclear(first(of, Vec::new()));
        assert_eq!(left_open.pids, pids);
        assert!(left_open.why.contains(why), "{left_open}");
    }
    let no_ledger = one();
    let left_open =
        unclear(no_ledger.session_of(&no_ledger.runners[0], &Err("ledger: EIO".into())));
    assert!(left_open.why.contains("ledger: EIO"), "{left_open}");

    let mut none = no_app_start;
    none.candidates.clear();
    let no_start = unclear(first(&none, Vec::new()));
    assert!(no_start.pids.is_empty());
    assert!(
        no_start.why.contains("the app's start was not read"),
        "{no_start}"
    );

    none.runners[0].started = Ok(20);
    assert_eq!(first(&none, Vec::new()), Session::NotFound);
    let no_ledger = unclear(none.session_of(&none.runners[0], &Err("ledger: EIO".into())));
    assert!(no_ledger.pids.is_empty());
    assert!(no_ledger.why.contains("ledger: EIO"), "{no_ledger}");

    none.unread_candidates = vec![(60, "pid 60 was not read".into())];
    assert_eq!(unclear(first(&none, Vec::new())).pids, [60]);
}

// red when the first match of the search is taken for the session
#[test]
fn the_session_is_the_xcodebuild_and_not_what_names_it() {
    let id = format!("id={UDID}");
    let xcodebuild = ["/usr/bin/xcodebuild", "test", "-destination", &id];
    let line = format!("xcodebuild test -scheme SmixRunner -destination {id}");
    let mut table = vec![
        process(30, 1, 10, &["/bin/sh", "-c", &line]),
        process(31, 1, 10, &["pgrep", "-f", &line]),
        // the session's child before it runs another program, listed first
        process(33, 40, 10, &xcodebuild),
        process(40, 30, 10, &xcodebuild),
    ];
    let of = |device: &str, table: &[Candidate]| {
        first(
            &seen(vec![runner(22095, device, 20)], table.to_vec()),
            Vec::new(),
        )
    };
    assert_eq!(of(UDID, &table), Session::Pid(40));
    assert_eq!(of(UDID, &table[..2]), Session::NotFound);
    assert_eq!(of(OTHER, &table), Session::NotFound);

    // red when the first of two sessions is taken
    table.push(session(50, 10));
    let both = unclear(of(UDID, &table));
    assert_eq!(both.pids, [40, 50]);
    assert!(both.why.contains("more than one"), "{both}");
}

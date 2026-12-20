use super::*;
use crate::cmd::host_read_back::runner::tests::{process, read, why};
use serde_json::json;

const FIRST: &str = "Thu Aug  6 10:00:00 2026";
const LATER: &str = "Thu Aug  6 10:05:00 2026";

/// The looking that read `start` at its last two looks.
fn read_last(start: Start) -> looked::Looked<Start> {
    read_after(Some(start), start)
}

/// The looking that read `previous` at the look before its last, `start`.
fn read_after(previous: Option<Start>, start: Start) -> looked::Looked<Start> {
    looked::Looked {
        read: start,
        previous,
        took: Duration::ZERO,
    }
}

/// No process is asked about unless the port was silent.
fn not_asked(proc: &ProcIdentity) -> Result<bool, String> {
    panic!("asked whether {proc:?} runs")
}

/// A cycle on 22087 of the process 41 started at [`FIRST`], whose port
/// said `before`, read as the process `now` and `start`.
fn a_cycle(before: Start, now: (u32, &str), start: Start) -> (serde_json::Value, Verified) {
    let was = Ok(Some(process(41, FIRST)));
    let now = Ok(Some((22087, process(now.0, now.1))));
    let (after, verified) = cycled(22087, was, before, now, read_last(start), |_| Ok(true));
    (read(after), verified)
}

#[test]
fn a_cycle_is_told_by_the_start_the_runner_says_whatever_its_process() {
    for now in [(41, FIRST), (57, LATER)] {
        let (after, verified) = a_cycle(Start::At(1000), now, Start::At(2000));
        assert_eq!(verified, Verified::read_in_a_test(), "{now:?}");
        assert_eq!(
            after,
            json!({
                "port": 22087, "recorded": true, "answers": true,
                "pid": now.0, "startedAt": now.1, "startedAtMs": 2000
            })
        );
        let (after, verified) = a_cycle(Start::At(1000), now, Start::At(1000));
        assert_eq!(after["startedAtMs"], 1000);
        assert_eq!(
            verified,
            Verified::differs(
                Cause::Host,
                ReadValue::of(1000.into()),
                "the runner on port 22087 answers with the same start (1000) as before the \
                 cycle: its service was not restarted",
            ),
            "{now:?}"
        );
    }
    // the ledger is not needed where the runner says its start
    let now = Ok(Some((22087, process(41, FIRST))));
    let unread = Err("EIO".into());
    let (_, verified) = cycled(
        22087,
        unread,
        Start::At(1000),
        now,
        read_last(Start::At(2000)),
        not_asked,
    );
    assert_eq!(verified, Verified::read_in_a_test());
}

#[test]
fn the_start_from_before_after_a_look_that_read_another_is_not_yet_a_service_not_restarted() {
    let was = || Ok(Some(process(41, FIRST)));
    let now = || Ok(Some((22087, process(41, FIRST))));
    let at = |previous| {
        let looked = read_after(previous, Start::At(1000));
        cycled(22087, was(), Start::At(1000), now(), looked, not_asked).1
    };
    let cases = [
        (Start::Silent, "no answer", ReadValue::word("silent")),
        (
            Start::CutShort,
            "an answer cut short",
            ReadValue::word("cut short"),
        ),
        (
            Start::At(3000),
            "the start 3000",
            ReadValue::of(3000.into()),
        ),
    ];
    for (older, said, value) in cases {
        let verified = at(Some(older));
        assert!(
            matches!(verified, Verified::Unread(_)),
            "{older:?}: {verified:?}"
        );
        assert_eq!(
            why(&verified),
            format!(
                "/health on port 22087 read {said} at one look and the start 1000 at the next \
                 after the cycle, the last being the start from before it, so whether its \
                 service was restarted is not settled"
            ),
        );
        let reads = verified.last_reads().expect("both reads");
        assert_eq!(reads, &[value, ReadValue::of(1000.into())]);
    }
    assert!(matches!(at(Some(Start::At(1000))), Verified::Differs(_)));
    let one = at(None);
    assert!(
        why(&one).contains("no read before the last is known"),
        "{one:?}"
    );
    assert!(!why(&one).contains("was not restarted"), "{one:?}");
}

#[test]
fn a_runner_that_does_not_say_its_start_leaves_a_cycle_in_its_process_unread() {
    let older = "the runner on port 22087 does not say when its service started: it is older \
                 than this smix, so a restart inside the same process cannot be told from none";
    let silent = "/health on port 22087 gave no answer before the cycle";
    let cut = "an answer of /health on port 22087 was cut short";
    let cases = [
        (Start::Unsaid, Start::At(2000), older),
        (Start::At(1000), Start::Unsaid, older),
        (Start::Unsaid, Start::Unsaid, older),
        (Start::Silent, Start::Unsaid, older),
        (Start::Silent, Start::At(2000), silent),
        (Start::CutShort, Start::At(2000), cut),
        (Start::At(1000), Start::CutShort, cut),
        (Start::Unsaid, Start::CutShort, cut),
    ];
    for (before, start, want) in cases {
        let (after, verified) = a_cycle(before, (41, FIRST), start);
        let at = format!("{before:?} {start:?}: {verified:?}");
        assert!(matches!(verified, Verified::Unread(_)), "{at}");
        assert!(why(&verified).starts_with(want), "{at}");
        assert_eq!(after["answers"], true, "{at}");
        // a row naming another process tells a cycle without the start; a
        // pid handed out again to a process started later is another one
        for now in [(57, LATER), (41, LATER)] {
            let (_, verified) = a_cycle(before, now, start);
            assert_eq!(verified, Verified::read_in_a_test(), "{at} {now:?}");
        }
    }
}

#[test]
fn a_cycle_after_which_the_ledger_or_the_port_lacks_the_runner_is_not_one() {
    let (after, verified) = a_cycle(Start::At(1000), (57, LATER), Start::Silent);
    assert!(why(&verified).contains("nothing answered /health on port 22087"));
    assert_eq!(after["answers"], false);

    let now = || Ok(Some((22087, process(57, LATER))));
    let unread = cycled(
        22087,
        Err("EIO".into()),
        Start::Unsaid,
        now(),
        read_last(Start::Unsaid),
        not_asked,
    );
    assert!(why(&unread.1).contains("before the cycle"));
    assert!(why(&unread.1).contains("EIO"));

    let was = Ok(Some(process(41, FIRST)));
    let gone = cycled(
        22087,
        was,
        Start::At(1000),
        Ok(None),
        read_last(Start::At(2000)),
        not_asked,
    );
    assert!(why(&gone.1).contains("records no runner"));
    assert!(read(gone.0)["pid"].is_null());
}

/// A silent port after a cycle in place: the runner may be restarting for
/// as long as its process is there, whatever was heard before the cycle.
#[test]
fn a_service_not_back_within_the_bound_failed_only_with_its_process() {
    let was = || Ok(Some(process(41, FIRST)));
    let silent = |was, before, now: (u32, &str), runs: Result<bool, String>| {
        let row = Ok(Some((22087, process(now.0, now.1))));
        let (after, verified) =
            cycled(22087, was, before, row, read_last(Start::Silent), |asked| {
                assert_eq!(asked.pid, now.0);
                runs.clone()
            });
        assert_eq!(read(after)["answers"], false);
        verified
    };
    for before in [
        Start::At(1000),
        Start::Unsaid,
        Start::CutShort,
        Start::Silent,
    ] {
        let running = silent(was(), before, (41, FIRST), Ok(true));
        assert!(
            matches!(running, Verified::Unread(_)),
            "{before:?}: {running:?}"
        );
        let said = why(&running);
        assert!(
            said.contains("within the 8 s bound") && said.contains("(pid 41) still runs: it may"),
            "{said}"
        );
        assert_eq!(
            said.contains("answered /health before the cycle"),
            before != Start::Silent,
            "{said}"
        );
        let unprobed = silent(was(), before, (41, FIRST), Err("EPERM".into()));
        assert!(
            matches!(unprobed, Verified::Unread(_)),
            "{before:?}: {unprobed:?}"
        );
        assert!(why(&unprobed).ends_with("(pid 41) still runs could not be read: EPERM"));

        let ended = silent(was(), before, (41, FIRST), Ok(false));
        let another = silent(was(), before, (57, LATER), Ok(true));
        for failed in [ended, another] {
            assert!(
                matches!(failed, Verified::Differs(_)),
                "{before:?}: {failed:?}"
            );
        }
    }
    let unread = silent(Err("EIO".into()), Start::Silent, (41, FIRST), Ok(true));
    assert!(matches!(unread, Verified::Unread(_)), "{unread:?}");
    assert!(why(&unread).contains("ledger could not be read before the cycle"));
    assert!(why(&unread).ends_with("EIO"), "{unread:?}");
    let ended = silent(Err("EIO".into()), Start::Silent, (41, FIRST), Ok(false));
    assert!(matches!(ended, Verified::Differs(_)), "{ended:?}");
}

/// The port as a restart in place leaves it: the old service for a moment,
/// nothing for the grace and a little more, then the new one.
#[tokio::test(start_paused = true)]
async fn a_cycled_runner_is_looked_at_until_past_its_restart_grace() {
    let began = tokio::time::Instant::now();
    let back = SOFT_CYCLE_GRACE + Duration::from_secs(1);
    let look = || match began.elapsed() {
        at if at < Duration::from_millis(200) => Start::At(1000),
        at if at < back => Start::Silent,
        _ => Start::At(2000),
    };
    let looked = Start::after_a_cycle(Start::At(1000), look).await;
    assert_eq!(looked.read, Start::At(2000), "after {:?}", looked.took);
    let looked = Start::after_a_cycle(Start::At(1000), || Start::Silent).await;
    assert_eq!(looked.read, Start::Silent);
    assert!(looked.took >= CYCLE_BOUND, "{:?}", looked.took);
}

#[test]
fn a_cycle_is_looked_at_again_only_while_another_look_can_tell_more() {
    let again = [
        (Start::At(1000), Start::At(1000)),
        (Start::At(1000), Start::Silent),
        (Start::Unsaid, Start::Silent),
        (Start::Silent, Start::Silent),
        (Start::At(1000), Start::CutShort),
        (Start::Unsaid, Start::CutShort),
    ];
    let settled = [
        (Start::At(1000), Start::At(2000)),
        (Start::At(1000), Start::Unsaid),
        (Start::Unsaid, Start::At(2000)),
        (Start::Unsaid, Start::Unsaid),
        (Start::Silent, Start::At(2000)),
        (Start::Silent, Start::Unsaid),
    ];
    for (before, start) in again {
        assert!(start.may_still_change(before), "{before:?} {start:?}");
    }
    for (before, start) in settled {
        assert!(!start.may_still_change(before), "{before:?} {start:?}");
    }
}

use super::*;
use serde_json::json;
use smix_runner_wire::ReadOutcome;

fn why(verified: &Verified) -> &str {
    verified.why().expect("verified")
}

fn read(after: Option<Object>) -> serde_json::Value {
    serde_json::Value::Object(after.expect("something was read"))
}

fn process(pid: u32, started_at: &str) -> ProcIdentity {
    ProcIdentity {
        pid,
        started_at: started_at.into(),
        cmd: "xcodebuild test-without-building".into(),
    }
}

#[test]
fn a_runner_is_up_when_its_row_names_the_port_and_the_port_answers() {
    let (after, verified) = serving(22087, Ok(Some(22087)), |_| true);
    assert_eq!(verified, Verified::read_in_a_test());
    assert_eq!(
        read(after),
        json!({ "port": 22087, "recorded": true, "answers": true })
    );

    let (after, verified) = serving(22087, Ok(Some(22091)), |_| true);
    assert!(why(&verified).contains("on port 22091, not on 22087"));
    assert_eq!(read(after)["port"], 22091);

    let (_, verified) = serving(22087, Ok(Some(22087)), |_| false);
    assert!(why(&verified).contains("nothing answered /health on port 22087"));

    let (after, verified) = serving(22087, Ok(None), |_| true);
    assert!(why(&verified).contains("records no runner"));
    assert_eq!(read(after)["recorded"], false);

    let (after, verified) = serving(22087, Err("not JSON".into()), |_| true);
    assert!(after.is_none());
    assert!(why(&verified).contains("not JSON"));
}

const FIRST: &str = "Thu Aug  6 10:00:00 2026";
const LATER: &str = "Thu Aug  6 10:05:00 2026";

/// The looking that ended with `start`.
fn read_last(start: Start) -> looked::Looked<Start> {
    looked::Looked {
        read: start,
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

#[test]
fn a_runner_is_down_when_its_row_is_gone_and_its_port_refuses() {
    let (after, verified) = stopped(Some(22087), Ok(None), |_| HealthRead::Refused);
    assert_eq!(verified, Verified::read_in_a_test());
    assert_eq!(
        read(after),
        json!({ "port": 22087, "recorded": false, "answers": false })
    );

    let (_, verified) = stopped(Some(22087), Ok(Some(22087)), |_| HealthRead::Refused);
    assert!(why(&verified).contains("still records a runner on port 22087"));

    let (after, verified) = stopped(Some(22087), Ok(None), |_| HealthRead::Answers);
    assert!(why(&verified).contains("still answers /health on port 22087"));
    assert_eq!(read(after)["answers"], true);

    // an Android runner with no row before: no port to ask
    let (after, verified) = stopped(None, Ok(None), |_| panic!("no port to ask"));
    assert_eq!(verified, Verified::read_in_a_test());
    assert_eq!(
        read(after),
        json!({ "port": null, "recorded": false, "answers": null })
    );

    let (_, verified) = stopped(Some(22087), Err("EIO".into()), |_| HealthRead::Refused);
    assert!(why(&verified).contains("EIO"));
}

#[test]
fn a_port_that_did_not_refuse_and_did_not_answer_is_not_a_closed_one() {
    let silent = |_| HealthRead::Inconclusive("no status line within 2s".into());
    let (after, verified) = stopped(Some(22087), Ok(None), silent);
    let said = why(&verified);
    assert!(
        said.contains("port 22087 could not be told") && said.contains("no status line"),
        "{said}"
    );
    assert!(read(after)["answers"].is_null());
}

#[test]
fn an_android_runner_is_down_when_the_device_has_no_process_of_it() {
    let host = || stopped(Some(22093), Ok(None), |_| HealthRead::Refused);
    let (after, verified) = stopped_on_android("emulator-5998", host(), Ok((false, None)));
    assert_eq!(verified, Verified::read_in_a_test());
    assert_eq!(
        read(after),
        json!({ "port": 22093, "recorded": false, "answers": false, "running": false })
    );

    let (after, verified) = stopped_on_android("emulator-5998", host(), Ok((true, Some(true))));
    assert_eq!(verified.read_outcome(), ReadOutcome::Differs);
    assert!(why(&verified).contains("still running on emulator-5998"));
    assert_eq!(read(after)["running"], true);

    let (after, verified) =
        stopped_on_android("emulator-5998", host(), Err("device offline".into()));
    assert!(why(&verified).contains("device offline"));
    assert!(read(after)["running"].is_null());

    // still there at the only look there was: it may be ending
    let (after, verified) = stopped_on_android("emulator-5998", host(), Ok((true, None)));
    assert_eq!(verified.read_outcome(), ReadOutcome::Unread);
    assert!(why(&verified).contains("no read before the last is known"));
    assert_eq!(read(after)["running"], true);

    // what the host's side found wrong is said first
    let row_left = stopped(Some(22093), Ok(Some(22093)), |_| HealthRead::Refused);
    let (_, verified) = stopped_on_android("emulator-5998", row_left, Ok((true, Some(true))));
    assert!(why(&verified).contains("still records a runner"));
}

#[test]
fn a_stop_is_not_read_back_when_the_ledger_was_unreadable_before_it() {
    assert_eq!(
        known_before(None, Verified::read_in_a_test()),
        Verified::read_in_a_test()
    );
    let unread = known_before(Some("not JSON"), Verified::read_in_a_test());
    assert!(why(&unread).contains("before the runner was stopped"));
    assert!(why(&unread).contains("not JSON"));
    let other = known_before(
        Some("not JSON"),
        Verified::differs(Cause::Smix, ReadValue::flag(true), "the row is there"),
    );
    assert_eq!(why(&other), "the row is there");
}

/// Every answer the port gives, with every ledger row read before and
/// after, on the host alone and with each thing the device said.
#[test]
fn every_stop_ends_in_a_result_whatever_the_ledger_and_the_port_said() {
    use crate::outcome::held::{devices, held};
    let healths = || {
        let all = [
            HealthRead::Answers,
            HealthRead::Refused,
            HealthRead::Inconclusive("no status line within 2s".into()),
        ];
        for heard in &all {
            match heard {
                HealthRead::Answers | HealthRead::Refused | HealthRead::Inconclusive(_) => {}
            }
        }
        all
    };
    let recorded = || [Ok(None), Ok(Some(22087)), Err("EIO".to_string())];
    let on_device = [
        None,
        Some(Ok((true, Some(true)))),
        Some(Ok((true, None))),
        Some(Ok((false, Some(true)))),
        Some(Err("adb: offline".into())),
    ];
    let (mut built, mut as_asked) = (0, 0);
    for device in devices() {
        for port in [Some(22087), None] {
            for row in recorded() {
                for heard in healths() {
                    for unread_before in [None, Some("not JSON")] {
                        for running in &on_device {
                            let host = stopped(port, row.clone(), |_| heard.clone());
                            let host = (host.0, known_before(unread_before, host.1));
                            let (after, verified) = match running {
                                None => host,
                                Some(running) => stopped_on_android("S", host, running.clone()),
                            };
                            let yes = matches!(verified, Verified::Matched(_));
                            let at = format!(
                                "{device:?} {port:?} {row:?} {heard:?} {unread_before:?} {running:?}"
                            );
                            let device = device.clone();
                            held("runner down", yes, &at, || {
                                changes::RUNNER_DOWN
                                    .done(Some(device), verified)
                                    .after_read(after.as_ref())
                            });
                            built += 1;
                            as_asked += usize::from(yes);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(built, 4 * 2 * 3 * 3 * 2 * 5);
    assert!(as_asked > 0, "no stop was read as asked");
}

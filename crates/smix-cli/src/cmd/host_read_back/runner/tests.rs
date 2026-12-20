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

#[test]
fn a_cycle_is_read_back_only_by_a_row_that_names_another_process() {
    let before = || Ok(Some(process(41, "Thu Aug  6 10:00:00 2026")));
    let after = |pid, at: &str| Ok(Some((22087, process(pid, at))));

    let (read_after, verified) = cycled(
        22087,
        before(),
        after(57, "Thu Aug  6 10:05:00 2026"),
        |_| true,
    );
    assert_eq!(verified, Verified::read_in_a_test());
    assert_eq!(
        read(read_after),
        json!({
            "port": 22087, "recorded": true, "answers": true,
            "pid": 57, "startedAt": "Thu Aug  6 10:05:00 2026"
        })
    );
    // a pid handed out again to a process started later is another process
    let reused = cycled(
        22087,
        before(),
        after(41, "Thu Aug  6 10:05:00 2026"),
        |_| true,
    );
    assert_eq!(reused.1, Verified::read_in_a_test());

    let same = cycled(
        22087,
        before(),
        after(41, "Thu Aug  6 10:00:00 2026"),
        |_| true,
    );
    let said = why(&same.1);
    assert!(said.contains("the same runner process"), "{said}");
    assert!(said.contains("pid 41"), "{said}");

    let silent = cycled(
        22087,
        before(),
        after(57, "Thu Aug  6 10:05:00 2026"),
        |_| false,
    );
    assert!(why(&silent.1).contains("nothing answered /health on port 22087"));
    let unread = cycled(
        22087,
        Err("EIO".into()),
        after(57, "Thu Aug  6 10:05:00 2026"),
        |_| true,
    );
    assert!(why(&unread.1).contains("before the cycle"));
    assert!(why(&unread.1).contains("EIO"));
    let gone = cycled(22087, before(), Ok(None), |_| true);
    assert!(why(&gone.1).contains("records no runner"));
    assert!(read(gone.0)["pid"].is_null());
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
    assert!(why(&verified).contains("the look before the last read none"));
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

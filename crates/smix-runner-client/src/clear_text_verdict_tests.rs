use super::{HttpRunnerClient, RunnerTransportError};
use crate::client::clear_text::ClearTextRes;

fn res(ok: Option<bool>, status: Option<&str>) -> ClearTextRes {
    ClearTextRes {
        ok,
        status: status.map(str::to_string),
        method: Some("set-text".into()),
        saw: None,
        held: None,
    }
}

#[test]
fn a_route_that_ran_out_of_time_says_where() {
    // The runner stops a clear once its own limit is spent rather than
    // let the host give up on it; the answer names the stage and what
    // each took, and a plain "ok:false" would throw that away.
    let mut r = res(Some(false), Some("route_limit_spent"));
    r.saw = Some(
        "stopped before readback, its limit spent; focus=6003 idle=500 tookMs=19004 limitMs=19000"
            .into(),
    );
    match HttpRunnerClient::clear_text_verdict(r) {
        Err(RunnerTransportError::RefusedNaming { kind, saw, .. }) => {
            assert_eq!(kind, "route_limit_spent");
            assert!(saw.contains("stopped before readback"), "{saw}");
        }
        other => panic!("expected the reason named, got {other:?}"),
    }
}

#[test]
fn a_field_left_holding_text_says_how_much() {
    let mut r = res(Some(false), Some("field_not_empty"));
    r.held = Some(4);
    match HttpRunnerClient::clear_text_verdict(r) {
        Err(RunnerTransportError::RefusedNaming { kind, saw, .. }) => {
            assert_eq!(kind, "field_not_empty");
            assert!(saw.contains("4"), "{saw}");
        }
        other => panic!("expected the reason named, got {other:?}"),
    }
}

#[test]
fn the_runners_own_answer_is_what_decides() {
    // `ok:false` with the older field still saying "ok" is the
    // shape that matters: the runner read the field back, found
    // characters in it, and said so in the newer word. Reading only
    // the older one called that a success.
    let e = HttpRunnerClient::clear_text_verdict(res(Some(false), Some("ok")));
    assert!(matches!(e, Err(RunnerTransportError::Refused { .. })));
    assert_eq!(
        HttpRunnerClient::clear_text_verdict(res(Some(true), None)).unwrap(),
        "set-text"
    );
}

#[test]
fn a_runner_too_old_to_send_ok_is_read_by_its_older_word() {
    assert_eq!(
        HttpRunnerClient::clear_text_verdict(res(None, Some("ok"))).unwrap(),
        "set-text"
    );
    assert!(HttpRunnerClient::clear_text_verdict(res(None, Some("field_not_empty"))).is_err());
}

#[test]
fn an_answer_to_neither_is_not_a_success() {
    // Silence is not consent: a payload carrying neither field is a
    // runner that did not answer, and the three call sites used to
    // read that as "status is not ok" only by accident.
    assert!(HttpRunnerClient::clear_text_verdict(res(None, None)).is_err());
}

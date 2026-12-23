use super::typed_answer::TypedAnswer;
use super::{HttpRunnerClient, RunnerTransportError};

fn res(ok: Option<bool>, status: Option<&str>) -> TypedAnswer {
    TypedAnswer {
        ok,
        status: status.map(str::to_string),
        method: Some("set-text".into()),
        ..TypedAnswer::default()
    }
}

fn method(r: TypedAnswer) -> String {
    HttpRunnerClient::clear_text_verdict(r)
        .unwrap()
        .method
        .unwrap()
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
fn a_field_left_full_or_a_focus_elsewhere_is_handed_to_the_driver() {
    // both are answers about the field the driver reads; refusing them
    // here made the focus refusal a transport error
    let mut full = res(Some(false), Some("field_not_empty"));
    full.error = Some("field_not_empty".into());
    full.held = Some(4);
    let answer = HttpRunnerClient::clear_text_verdict(full).expect("handed on");
    assert_eq!(answer.error.as_deref(), Some("field_not_empty"));
    let elsewhere: TypedAnswer = serde_json::from_value(serde_json::json!({
        "ok": false, "error": "focus_not_in_target",
        "focused": {"identifier": "", "type": "android.widget.EditText", "frame": [10.0, 20.0, 100.0, 50.0]},
        "tappedTakesText": true, "waitedMs": 6000, "saw": "the focus is elsewhere"
    }))
    .unwrap();
    let answer = HttpRunnerClient::clear_text_verdict(elsewhere).expect("handed on");
    assert_eq!(answer.error.as_deref(), Some("focus_not_in_target"));
    assert_eq!(
        answer.focused.unwrap().frame,
        Some([10.0, 20.0, 100.0, 50.0])
    );
    let bare = HttpRunnerClient::clear_text_verdict(res(Some(false), None));
    assert!(
        matches!(bare, Err(RunnerTransportError::Refused { .. })),
        "{bare:?}"
    );
}

#[test]
fn an_older_field_not_empty_is_the_fields_only_with_text_counted_in_it() {
    let mut left = res(Some(false), Some("field_not_empty"));
    left.held = Some(3);
    let answer = HttpRunnerClient::clear_text_verdict(left).expect("text was counted in the field");
    assert_eq!(answer.held, Some(3));

    let mut refused = 0;
    for held in [Some(-1), Some(0), None] {
        let mut nothing_counted = res(Some(false), Some("field_not_empty"));
        nothing_counted.held = held;
        let e =
            HttpRunnerClient::clear_text_verdict(nothing_counted).expect_err("no text was counted");
        assert!(
            matches!(&e, RunnerTransportError::RefusedNaming { kind, .. } if kind == "field_not_empty"),
            "{held:?}: {e:?}"
        );
        refused += 1;
    }
    assert_eq!(refused, 3);
}

#[test]
fn the_runners_own_answer_is_what_decides() {
    // `ok:false` with the older field still saying "ok" is the
    // shape that matters: the runner read the field back, found
    // characters in it, and said so in the newer word. Reading only
    // the older one called that a success.
    let e = HttpRunnerClient::clear_text_verdict(res(Some(false), Some("ok")));
    assert!(matches!(e, Err(RunnerTransportError::Refused { .. })));
    assert_eq!(method(res(Some(true), None)), "set-text");
}

#[test]
fn a_runner_too_old_to_send_ok_is_read_by_its_older_word() {
    assert_eq!(method(res(None, Some("ok"))), "set-text");
}

#[test]
fn an_answer_to_neither_is_not_a_success() {
    // Silence is not consent: a payload carrying neither field is a
    // runner that did not answer, and the three call sites used to
    // read that as "status is not ok" only by accident.
    assert!(HttpRunnerClient::clear_text_verdict(res(None, None)).is_err());
}

#[test]
fn a_clear_that_lost_its_field_is_handed_on_only_with_its_keys_counted() {
    let of = |status: &str, deletes, clears| TypedAnswer {
        deletes,
        clears,
        held: Some(-1),
        ..res(Some(false), Some(status))
    };
    for handed in [
        of("no_focused_field", Some(0), Some(0)),
        of("focus_left", Some(16), Some(1)),
        of("field_left", Some(0), Some(1)),
    ] {
        let status = handed.status.clone();
        let answer = HttpRunnerClient::clear_text_verdict(handed).expect("handed on");
        assert_eq!(answer.status, status);
    }
    let mut refused = 0;
    for kept in [
        // the delete keys went to whatever held the focus
        of("no_focused_field", Some(64), Some(1)),
        of("no_focused_field", Some(64), Some(0)),
        // the field was emptied by a set, and then not found again
        of("no_focused_field", Some(0), Some(1)),
        of("no_focused_field", None, None),
        of("focus_left", None, None),
        of("field_left", None, None),
    ] {
        let status = kept.status.clone();
        let e = HttpRunnerClient::clear_text_verdict(kept).expect_err("refused as before");
        let RunnerTransportError::RefusedNaming { kind, saw, .. } = e else {
            panic!("{status:?}");
        };
        assert_eq!(Some(kind), status);
        assert_eq!(saw, "method=set-text held=-1");
        refused += 1;
    }
    assert_eq!(refused, 6);
}

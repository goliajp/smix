use super::*;
use serde_json::json;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadOutcome;
use smix_runner_wire::typed::FocusNotJudged;

fn answer(body: serde_json::Value) -> TypedAnswer {
    serde_json::from_value(body).expect("a typed answer")
}

fn email() -> Selector {
    serde_json::from_value(json!({"text": "Email"})).unwrap()
}

fn of(body: serde_json::Value, ask: &TypedAsk) -> Result<TypedRead, ExpectationFailure> {
    read_of(
        "fill",
        "/fill",
        Some(&email()),
        answer(body),
        ask,
        TappedSaid::NotAsked,
    )
}

fn differs_body() -> serde_json::Value {
    json!({"ok": false, "error": "text_did_not_land", "readOutcome": "differs", "masked": false,
           "identifiedBy": "node", "typedLength": 7, "beforeLength": 0, "heldLength": 8,
           "heldText": "555-1234", "saw": "lengths"})
}

#[test]
fn every_failure_of_a_reading_is_the_apps_by_the_table() {
    let ask = TypedAsk::default();
    let rows = [
        differs_body(),
        json!({"error": "text_did_not_land", "readOutcome": "differs", "masked": false, "typedLength": 3,
               "heldLength": 2, "heldText": "ab", "message": "chunk missed"}),
        json!({"error": "text_did_not_land", "readOutcome": "unread", "unreadBecause": "still_changing",
               "masked": false, "typedLength": 3, "heldLength": 2, "heldText": "ab",
               "previousLength": 1, "previousText": "a"}),
        json!({"ok": false, "error": "field_not_empty", "masked": false, "beforeLength": 3,
               "remainsLength": 1, "remainsText": "x", "clears": 2}),
        json!({"ok": false, "error": "field_not_empty", "unreadBecause": "read_failed", "masked": false,
               "beforeLength": 3, "clears": 2}),
    ];
    let mut walked = 0;
    for body in rows {
        let e = of(body.clone(), &ask).expect_err("a failure");
        assert_eq!(e.code, FailureCode::AssertionFailed, "{body}");
        assert_eq!(
            e.cause,
            FailureCode::AssertionFailed.usual_cause(),
            "{body}"
        );
        assert_ne!(e.cause, Cause::Unknown, "{body}");
        assert!(e.typed.is_some(), "{body}");
        walked += 1;
    }
    assert_eq!(walked, 5);
}

#[test]
fn a_differs_says_what_the_field_read_and_not_what_was_typed() {
    let e = of(differs_body(), &TypedAsk::default()).unwrap_err();
    assert_eq!(e.message.matches("555-1234").count(), 1, "{}", e.message);
    assert_eq!(e.message.matches("5551234").count(), 0, "{}", e.message);
    let typed = e.typed.unwrap();
    assert_eq!(typed.after().unwrap().text.as_deref(), Some("555-1234"));
    assert!(matches!(typed.read_outcome(), ReadOutcome::Differs));
    let mut masked = differs_body();
    masked["masked"] = json!(true);
    let e = of(masked, &TypedAsk::default()).unwrap_err();
    assert!(
        e.message.contains("differs from the input"),
        "{}",
        e.message
    );
    assert!(
        e.message.contains('8') && e.message.contains('7'),
        "{}",
        e.message
    );
    assert!(!e.message.contains("555"), "{}", e.message);
    assert_eq!(e.typed.unwrap().after().unwrap().text, None);
}

#[test]
fn a_secret_is_dropped_by_the_host_whatever_the_runner_sent() {
    let mut body = differs_body();
    body["heldText"] = json!("HUNTER2");
    body["heldLength"] = json!(7);
    let secret = TypedAsk {
        reads: None,
        secret: true,
        ..TypedAsk::default()
    };
    let e = of(body.clone(), &secret).unwrap_err();
    let all = format!("{} {}", e.message, serde_json::to_string(&e).unwrap()).to_lowercase();
    assert_eq!(all.matches("hunter2").count(), 0, "{all}");
    assert!(e.message.contains('7'), "{}", e.message);
    let plain = of(body, &TypedAsk::default()).unwrap_err();
    assert_eq!(
        plain.message.matches("HUNTER2").count(),
        1,
        "{}",
        plain.message
    );
}

#[test]
fn a_runner_that_says_nothing_of_the_field_is_unread_or_refused_as_older() {
    let older = of(json!({"ok": true}), &TypedAsk::default()).expect("stands");
    assert!(matches!(older.read_outcome(), ReadOutcome::Unread));
    assert_eq!((older.before(), older.after()), (None, None));
    assert!(older.warning().is_some());
    let sent = read_of(
        "fill",
        "/fill",
        Some(&email()),
        answer(json!({"ok": true})),
        &TypedAsk::default(),
        TappedSaid::Sent,
    )
    .unwrap();
    assert_eq!(
        (sent.focus_not_judged(), sent.focus_judged()),
        (Some(FocusNotJudged::NoPositiveWord), None)
    );
    assert!(matches!(sent.read_outcome(), ReadOutcome::Unread));
    let refused = of(
        json!({"ok": false, "status": "text_did_not_land", "text": "abc", "before": "", "held": "ab"}),
        &TypedAsk::default(),
    )
    .unwrap_err();
    assert_eq!(refused.code, FailureCode::DriverError);
    assert!(
        refused
            .hint
            .as_deref()
            .unwrap_or("")
            .contains(smix_runner_wire::bring_up::REPLACE_RUNNER),
        "{:?}",
        refused.hint
    );
    assert!(refused.typed.is_none());
}

#[test]
fn every_word_a_runner_gives_for_an_unread_field_stands_with_a_reason() {
    let words = [
        "no_value",
        "field_left",
        "focus_moved",
        "read_failed",
        "still_changing",
        "same_as_placeholder",
    ];
    for w in words {
        let typed = of(
            json!({"ok": true, "readOutcome": "unread", "unreadBecause": w, "masked": false, "typedLength": 3,
                   "heldLength": 2, "heldText": "ab", "previousLength": 1, "previousText": "a"}),
            &TypedAsk::default(),
        )
        .expect("stands");
        assert!(matches!(typed.read_outcome(), ReadOutcome::Unread), "{w}");
        assert!(!typed.why().unwrap_or("").is_empty(), "{w}");
    }
    let focus = of(
        json!({"ok": false, "error": "focus_not_in_target", "saw": "elsewhere"}),
        &TypedAsk::default(),
    );
    assert!(focus.is_err());
}

#[test]
fn a_focus_not_judged_is_noted_on_the_reading() {
    let body = json!({"ok": true, "readOutcome": "unread", "unreadBecause": "no_value", "masked": false,
                      "typedLength": 3, "focusJudged": "noFocusSeen"});
    let typed = read_of(
        "fill",
        "/fill",
        Some(&email()),
        answer(body.clone()),
        &TypedAsk::default(),
        TappedSaid::Sent,
    )
    .unwrap();
    assert_eq!(typed.focus_not_judged(), Some(FocusNotJudged::NoFocusSeen));
    let why = typed.why().unwrap();
    assert!(
        why.ends_with("; the field has no value the runner can read"),
        "{why}"
    );
    let json = serde_json::to_value(&typed).unwrap();
    assert_eq!(json["focusJudged"], "noFocusSeen");
    let mut in_box = body;
    in_box["focusJudged"] = json!("inBox");
    let typed = read_of(
        "fill",
        "/fill",
        Some(&email()),
        answer(in_box),
        &TypedAsk::default(),
        TappedSaid::NotFoundAgain,
    )
    .unwrap();
    assert_eq!(typed.focus_not_judged(), None);
    assert_eq!(
        typed.why(),
        Some("the field has no value the runner can read")
    );
}

#[test]
fn a_refusal_names_the_route_that_gave_it_and_says_what_it_saw() {
    let refused = |body: serde_json::Value, ask: &TypedAsk| {
        of(body, ask).expect_err("a refusal of the runner").message
    };
    let plain = TypedAsk::default();
    let said = refused(json!({"ok": false}), &plain);
    assert!(said.contains("runner /fill answered ok:false — "), "{said}");
    let said = refused(json!({"ok": false, "error": "raised"}), &plain);
    assert!(
        said.contains("runner /fill refused: raised — no detail given"),
        "{said}"
    );
    let saw = json!({"ok": false, "error": "raised", "saw": "it held \"hunt\""});
    let said = refused(saw.clone(), &plain);
    assert!(said.contains("raised — it held \"hunt\""), "{said}");
    // a runner that ignores `secret` is not repeated
    let secret = TypedAsk {
        reads: None,
        secret: true,
        ..TypedAsk::default()
    };
    let said = refused(saw, &secret);
    assert!(
        said.contains("refused: raised — ") && !said.contains("hunt"),
        "{said}"
    );
    let cleared = cleared_of(
        "clear",
        "/clear",
        None,
        answer(json!({"ok": false})),
        &plain,
        TappedSaid::NotAsked,
    )
    .expect_err("a clear the runner did not do")
    .message;
    assert!(
        cleared.contains("runner /clear answered ok:false — "),
        "{cleared}"
    );
}

#[test]
fn typing_stopped_for_a_lost_field_says_what_the_runner_saw_and_never_a_secret() {
    let saw = "the focus left after 2 of 5 chunks, it held hunt";
    let secret = TypedAsk {
        secret: true,
        ..TypedAsk::default()
    };
    let mut walked = 0;
    for (word, ours, all_sent) in [
        (
            "focus_left",
            "the keyboard focus left the field before all the text was sent",
            "the keyboard focus left the field before all the text was sent",
        ),
        (
            "field_left",
            "the field left the screen before all the text was sent",
            "the field left the screen once the text was sent",
        ),
    ] {
        let mut body = json!({"error": word, "readOutcome": "unread", "unreadBecause": word,
            "focusJudged": "in", "beforeLength": 0, "chunksSent": 2, "saw": saw});
        let stopped = |body: &serde_json::Value, ask: &TypedAsk| {
            let e = read_of(
                "fill",
                "/input-text",
                Some(&email()),
                answer(body.clone()),
                ask,
                TappedSaid::Sent,
            )
            .expect_err("typing stopped");
            assert_eq!(e.code, FailureCode::AssertionFailed, "{word}");
            let typed = e.typed.expect("the reading");
            assert_eq!(typed.unread_because(), Some(word));
            assert!(
                e.message.contains("typing stopped before all the text"),
                "{}",
                e.message
            );
            e.message
        };
        assert!(stopped(&body, &TypedAsk::default()).ends_with(saw));
        assert!(stopped(&body, &secret).ends_with(ours));
        body.as_object_mut().unwrap().remove("saw");
        assert!(stopped(&body, &TypedAsk::default()).ends_with(ours));
        // the keys all went out and the field left: today's reading, in our words
        let stands = json!({"ok": true, "status": word, "readOutcome": "unread",
            "unreadBecause": word, "saw": saw});
        let typed = of(stands, &TypedAsk::default()).expect("stands");
        assert_eq!(typed.why(), Some(all_sent));
        walked += 1;
    }
    assert_eq!(walked, 2);
}

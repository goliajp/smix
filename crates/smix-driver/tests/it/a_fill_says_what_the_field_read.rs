//! A fill returns what the field read back after the keys, and a field
//! that reads other text than was typed fails as the app's.
//!
//! The runners read the field until two reads agree and answer
//! `readOutcome`; the host judges that answer in one place, the same for
//! both platforms. A field left full by the clear before a fill types
//! nothing.

use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver, TypedAsk};
use smix_error::{Cause, FailureCode};
use smix_runner_client::route_limits::{CLEAR_BOUND_MS, TYPED_READ_BOUND_MS, TYPED_READ_REST_MS};
use smix_runner_wire::ReadOutcome;
use smix_selector::{Selector, True};
use smix_selector_resolver::failure::ExpectationFailure;

use super::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, base, count};
use crate::plain_runner::{Answer, runner};

fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

fn ok(body: serde_json::Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

fn ios_answering(route: &'static str, answer: Answer) -> Runner {
    runner(&[(route, answer)], Answer::new("404 Not Found", ""))
}

fn ios(runner: &Runner) -> SimctlDriver {
    let mut d = SimctlDriver::new(HttpRunnerClient::with_base(base(runner)));
    d.set_settle(Settle::new(std::time::Duration::ZERO, 1));
    d
}

fn android(runner: &Runner) -> AndroidDriver {
    let mut d = AndroidDriver::new(HttpRunnerClient::with_base(base(runner)));
    d.set_settle(Settle::new(std::time::Duration::ZERO, 1));
    d
}

fn matched(typed: &str) -> serde_json::Value {
    let n = typed.chars().count();
    serde_json::json!({"ok": true, "readOutcome": "matched", "masked": false, "identifiedBy": "node",
                       "typedLength": n, "beforeLength": 0, "heldLength": n})
}

fn differs(typed: usize, read: &str, masked: bool) -> serde_json::Value {
    let mut body = serde_json::json!({"ok": false, "status": "text_did_not_land",
        "error": "text_did_not_land", "readOutcome": "differs", "masked": masked,
        "identifiedBy": "node", "typedLength": typed, "beforeLength": 0,
        "heldLength": read.chars().count(), "saw": "two reads agreed"});
    if !masked {
        body["heldText"] = read.into();
    }
    body
}

async fn ios_fill(
    answer: Answer,
    text: &str,
    ask: &TypedAsk,
) -> (Runner, Result<smix_driver::TypedRead, ExpectationFailure>) {
    let r = ios_answering("/fill", answer);
    let got = ios(&r).fill(&focused(), text, ask, None, false).await;
    (r, got)
}

async fn android_fill(
    paths: &[(&str, Answer)],
    text: &str,
    ask: &TypedAsk,
    clear_first: bool,
) -> (Runner, Result<smix_driver::TypedRead, ExpectationFailure>) {
    let r = runner(paths, Answer::new("404 Not Found", ""));
    let got = android(&r)
        .fill(&focused(), text, ask, None, clear_first)
        .await;
    (r, got)
}

#[test]
fn the_criterion_holds_every_case_both_runners_share() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-fixtures/text-landed/cases.json");
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the shared cases"))
            .expect("the cases parse");
    assert_eq!(cases.len(), 12);
    for c in &cases {
        let s = |k: &str| c[k].as_str().expect(k);
        let got = smix_driver::landed(s("before"), s("after"), s("want"), c["masked"] == true);
        assert_eq!(Some(got), c["landed"].as_bool(), "{}", s("name"));
    }
}

#[tokio::test]
async fn a_field_that_reads_the_text_typed_is_matched_on_both_platforms() {
    let ask = TypedAsk::default();
    let (_, ios_read) = ios_fill(ok(matched("abc")), "abc", &ask).await;
    let (_, android_read) =
        android_fill(&[("/input-text", ok(matched("abc")))], "abc", &ask, false).await;
    for read in [ios_read.expect("ios"), android_read.expect("android")] {
        assert!(matches!(read.read_outcome(), ReadOutcome::Matched));
        let after = read.after().expect("the read");
        assert_eq!((after.chars, after.text.as_deref()), (3, None));
    }
}

#[tokio::test]
async fn a_field_that_rewrites_the_text_fails_as_the_apps_and_says_what_it_read() {
    let ask = TypedAsk::default();
    let (_, got) = ios_fill(ok(differs(7, "555-1234", false)), "5551234", &ask).await;
    let e = got.expect_err("a field that reads other text");
    assert_eq!(e.code, FailureCode::AssertionFailed);
    assert_eq!(e.cause, Cause::App);
    assert_eq!(e.message.matches("555-1234").count(), 1, "{}", e.message);
    assert_eq!(e.message.matches("5551234").count(), 0, "{}", e.message);
    let typed = e.typed.expect("the reading");
    assert_eq!(
        typed.after().and_then(|a| a.text.as_deref()),
        Some("555-1234")
    );

    // a masking field: lengths only
    let (_, got) = ios_fill(ok(differs(7, "•••", true)), "hunter2", &ask).await;
    let e = got.expect_err("a masked field that reads fewer");
    assert_eq!(e.code, FailureCode::AssertionFailed);
    assert!(
        e.message.contains("differs from the input"),
        "{}",
        e.message
    );
    assert!(!e.message.contains('•'), "{}", e.message);
    assert_eq!(
        e.typed.expect("the reading").after().expect("read").text,
        None
    );
}

#[tokio::test]
async fn an_android_500_that_carries_a_reading_is_the_reading_and_one_without_is_not() {
    let ask = TypedAsk::default();
    let mut body = differs(3, "abd", false);
    body.as_object_mut().expect("an object").remove("ok");
    body["message"] = "input-text: the field held other text".into();
    let (_, got) = android_fill(
        &[(
            "/input-text",
            Answer::new("500 Internal Server Error", body.to_string()),
        )],
        "abc",
        &ask,
        false,
    )
    .await;
    let e = got.expect_err("the reading differs");
    assert_eq!(e.code, FailureCode::AssertionFailed);
    assert!(e.typed.is_some());

    // the pair: a 500 with no reading is the transport failure it was
    let (_, got) = android_fill(
        &[(
            "/input-text",
            Answer::new(
                "500 Internal Server Error",
                r#"{"error":"boom","message":"no node"}"#,
            ),
        )],
        "abc",
        &ask,
        false,
    )
    .await;
    let e = got.expect_err("a plain 500");
    assert_eq!(e.code, FailureCode::DriverError);
    assert!(e.typed.is_none());
}

#[tokio::test]
async fn a_field_left_full_by_the_clear_is_typed_into_never() {
    let ask = TypedAsk::default();
    let full = serde_json::json!({"ok": false, "status": "field_not_empty", "error": "field_not_empty",
        "method": "set-text", "deletes": 3, "held": 1, "masked": false, "beforeLength": 3,
        "clears": 2, "remainsLength": 1, "remainsText": "x", "saw": "1 character after 2 clears"});
    let (r, got) = android_fill(
        &[
            ("/clear-text", ok(full)),
            ("/input-text", ok(matched("abc"))),
        ],
        "abc",
        &ask,
        true,
    )
    .await;
    let e = got.expect_err("the field was left full");
    assert_eq!(
        (e.code, e.cause),
        (FailureCode::AssertionFailed, Cause::App)
    );
    let log = asked(&r);
    assert_eq!(
        (count(&log, "/clear-text"), count(&log, "/input-text")),
        (1, 0)
    );

    // the pair: a clear that empties the field is followed by the text
    let emptied = serde_json::json!({"ok": true, "status": "ok", "method": "set-text", "deletes": 3,
        "held": 0, "masked": false, "beforeLength": 3, "clears": 1});
    let (r, got) = android_fill(
        &[
            ("/clear-text", ok(emptied)),
            ("/input-text", ok(matched("abc"))),
        ],
        "abc",
        &ask,
        true,
    )
    .await;
    got.expect("typed after an empty clear");
    assert_eq!(count(&asked(&r), "/input-text"), 1);

    // the same refusal on iOS, from its /fill
    let full = serde_json::json!({"ok": false, "error": "field_not_empty", "masked": false,
        "beforeLength": 3, "remainsLength": 1, "remainsText": "x", "clears": 2});
    let (_, got) = ios_fill(ok(full), "abc", &ask).await;
    assert_eq!(
        got.expect_err("left full").code,
        FailureCode::AssertionFailed
    );
}

#[tokio::test]
async fn what_the_caller_asks_reaches_every_typing_request() {
    let asked_for = TypedAsk {
        reads: Some("ABC".into()),
        secret: true,
        ..TypedAsk::default()
    };
    let (ios_r, _) = ios_fill(ok(matched("abc")), "abc", &asked_for).await;
    let (android_r, _) = android_fill(
        &[
            (
                "/clear-text",
                ok(serde_json::json!({"ok": true, "status": "ok", "held": 0, "beforeLength": 0})),
            ),
            ("/input-text", ok(matched("abc"))),
        ],
        "abc",
        &asked_for,
        true,
    )
    .await;
    let bodies: Vec<serde_json::Value> = asked(&ios_r)
        .into_iter()
        .chain(asked(&android_r))
        .map(|(_, body)| body)
        .collect();
    assert_eq!(bodies.len(), 3, "/fill, /clear-text, /input-text");
    for body in &bodies {
        assert_eq!(body["secret"], true, "{body}");
    }
    // the read bounds go where the field is read after the keys
    for body in [&bodies[0], &bodies[2]] {
        assert_eq!(body["reads"], "ABC", "{body}");
        assert_eq!(body["readIntervalMs"], TYPED_READ_REST_MS, "{body}");
        assert_eq!(body["readBoundMs"], TYPED_READ_BOUND_MS, "{body}");
    }
    assert_eq!(bodies[0]["clearBoundMs"], CLEAR_BOUND_MS);
    assert_eq!(bodies[1]["clearBoundMs"], CLEAR_BOUND_MS);

    // the pair: neither key when not asked
    let (ios_r, _) = ios_fill(ok(matched("abc")), "abc", &TypedAsk::default()).await;
    let (android_r, _) = android_fill(
        &[("/input-text", ok(matched("abc")))],
        "abc",
        &TypedAsk::default(),
        false,
    )
    .await;
    for (_, body) in asked(&ios_r).into_iter().chain(asked(&android_r)) {
        let keys = body.as_object().expect("an object");
        assert!(
            !keys.contains_key("reads") && !keys.contains_key("secret"),
            "{body}"
        );
    }
}

#[tokio::test]
async fn a_runner_told_the_text_is_secret_that_sends_it_back_is_not_believed() {
    let secret = TypedAsk {
        reads: None,
        secret: true,
        ..TypedAsk::default()
    };
    let (_, got) = ios_fill(ok(differs(7, "HUNTER2", false)), "hunter2", &secret).await;
    let e = got.expect_err("differs");
    let all = format!(
        "{} {:?} {}",
        e.message,
        e.hint,
        serde_json::to_string(&e.typed).expect("json")
    );
    assert_eq!(all.to_lowercase().matches("hunter2").count(), 0, "{all}");
    assert!(e.message.contains('7'), "{}", e.message);

    // the pair: without `secret` the reading is said
    let (_, got) = ios_fill(
        ok(differs(7, "HUNTER2", false)),
        "hunter2",
        &TypedAsk::default(),
    )
    .await;
    assert_eq!(
        got.expect_err("differs").message.matches("HUNTER2").count(),
        1
    );
}

#[tokio::test]
async fn an_older_android_runner_that_says_the_text_did_not_land_is_told_to_be_brought_up_again() {
    let older = serde_json::json!({"ok": false, "status": "text_did_not_land", "text": "abc",
                                   "before": "", "held": "ab"});
    let (_, got) = android_fill(
        &[("/input-text", ok(older))],
        "abc",
        &TypedAsk::default(),
        false,
    )
    .await;
    let e = got.expect_err("an older runner's refusal");
    assert_eq!(e.code, FailureCode::DriverError);
    assert!(
        e.hint
            .as_deref()
            .unwrap_or_default()
            .contains("smix runner up"),
        "{:?}",
        e.hint
    );
    assert!(e.typed.is_none());

    // the pair: the same body as a new runner writes it is a reading
    let mut newer = differs(3, "ab", false);
    newer["text"] = "abc".into();
    let (_, got) = android_fill(
        &[("/input-text", ok(newer))],
        "abc",
        &TypedAsk::default(),
        false,
    )
    .await;
    assert_eq!(got.expect_err("differs").code, FailureCode::AssertionFailed);
}

#[tokio::test]
async fn a_runner_that_predates_the_read_leaves_the_field_unread_and_says_so() {
    let (_, got) = android_fill(
        &[(
            "/input-text",
            ok(serde_json::json!({"ok": true, "status": "ok"})),
        )],
        "abc",
        &TypedAsk::default(),
        false,
    )
    .await;
    let read = got.expect("an older runner's ok stands");
    assert!(matches!(read.read_outcome(), ReadOutcome::Unread));
    assert!(read.why().is_some_and(|w| !w.is_empty()));
    assert!(read.warning().is_some_and(|w| w.contains("smix runner up")));
    assert!(read.before().is_none() && read.after().is_none());
}

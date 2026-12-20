use std::sync::Arc;

use serde_json::{Value, json};
use smix_driver::looked::FOCUS_AFTER_TAP;
use smix_ffi::driving::{DriveError, SmixDriver, SmixSession, fill_identifier};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::{Answer, Asked};

async fn session_on(reading: Value) -> (Arc<SmixSession>, Asked) {
    session_on_screen(reading, json!([])).await
}

async fn session_on_screen(reading: Value, children: Value) -> (Arc<SmixSession>, Asked) {
    session_answering("/input-text", reading, children).await
}

/// A session on an iOS runner that answers `route` with `reading`.
async fn session_answering(
    route: &str,
    reading: Value,
    children: Value,
) -> (Arc<SmixSession>, Asked) {
    let (port, asked) = plain_runner::runner(
        &[
            (
                "/session/open",
                Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
            ),
            (
                "/health",
                Answer::new("200 OK", r#"{"ok":true,"runnerVersion":"27.0.0"}"#),
            ),
            (route, Answer::new("200 OK", reading.to_string())),
            (
                "/tree",
                Answer::new(
                    "200 OK",
                    json!({
                        "rawType": "other", "identifier": "root",
                        "bounds": {"x": 0, "y": 0, "w": 390, "h": 844},
                        "enabled": true, "selected": false, "hasFocus": false,
                        "visible": true, "children": children,
                    })
                    .to_string(),
                ),
            ),
        ],
        Answer::new("404 Not Found", ""),
    );
    let session = SmixDriver::new(port)
        .open_session("com.example.app".into(), None)
        .await
        .expect("session opens");
    (session, asked)
}

fn sent_input(asked: &Asked) -> Value {
    let log = asked.lock().expect("request log");
    let sent: Vec<_> = log
        .iter()
        .filter(|(path, _)| path == "/input-text")
        .collect();
    assert_eq!(sent.len(), 1, "{log:?}");
    assert_eq!(sent[0].1["text"], "hello");
    sent[0].1.clone()
}

fn failure(err: DriveError, expected_code: &str, expected_cause: &str) -> (String, Option<String>) {
    let DriveError::Transport {
        detail,
        code,
        whose,
        hint,
    } = err
    else {
        panic!("expected a transport failure, got {err:?}");
    };
    assert_eq!(
        (code.as_deref(), whose.as_str()),
        (Some(expected_code), expected_cause),
        "{detail}"
    );
    (detail, hint)
}

fn matched() -> Value {
    json!({
        "ok": true, "readOutcome": "matched", "typedLength": 5,
        "beforeLength": 0, "heldLength": 5, "masked": false,
    })
}

#[tokio::test]
async fn a_different_read_is_an_app_failure_and_a_secret_only_reports_lengths() {
    const HELD: &str = "held-sample";
    let differs = json!({
        "ok": false, "error": "text_did_not_land", "readOutcome": "differs",
        "typedLength": 5, "beforeLength": 0, "heldLength": HELD.len(), "heldText": HELD,
    });
    for (secret, occurrences) in [(false, 1), (true, 0)] {
        let (session, asked) = session_on(differs.clone()).await;
        let err = session
            .input_text("hello".into(), None, secret, None, None)
            .await
            .expect_err("a different value fails");
        let (detail, _) = failure(err, "ASSERTION_FAILED", "app");
        assert!(detail.contains("at two reads in a row"), "{detail}");
        assert_eq!(detail.matches(HELD).count(), occurrences, "{detail}");
        let sent = sent_input(&asked);
        if secret {
            assert_eq!(sent["secret"], true);
        }
    }
}

#[tokio::test]
async fn matched_and_unread_return_records_and_an_older_runner_leaves_a_warning() {
    let (session, asked) = session_on(matched()).await;
    let read = session
        .input_text("hello".into(), Some("HELLO".into()), false, None, None)
        .await
        .expect("matching read");
    assert_eq!(read.read_outcome, "matched");
    assert_eq!(
        (read.before_chars, read.after_chars, read.masked),
        (Some(0), Some(5), Some(false))
    );
    assert_eq!(sent_input(&asked)["reads"], "HELLO");

    let (session, _) = session_on(json!({
        "ok": true, "readOutcome": "unread", "unreadBecause": "no_value",
    }))
    .await;
    let read = session
        .input_text("hello".into(), None, false, None, None)
        .await
        .expect("unread is a record");
    assert_eq!(read.read_outcome, "unread");
    assert_eq!(
        read.why.as_deref(),
        Some("the field has no value the runner can read")
    );

    let (session, _) = session_on(json!({"ok": true})).await;
    let read = session
        .input_text("hello".into(), None, false, None, None)
        .await
        .expect("an older runner still answers");
    assert_eq!(read.read_outcome, "unread");
    assert!(
        read.warning
            .as_deref()
            .is_some_and(|w| w.contains("older than this smix"))
    );
}

#[tokio::test]
async fn a_tapped_id_is_sent_with_the_focus_bound_and_the_read_says_where_focus_was() {
    let mut reading = matched();
    reading["focusJudged"] = json!("in");
    let (session, asked) = session_on(reading).await;
    let read = session
        .input_text("hello".into(), None, false, Some("email".into()), None)
        .await
        .expect("typed into the tapped field");
    let sent = sent_input(&asked);
    assert_eq!(sent["tapped"], json!({"identifier": "email"}));
    assert_eq!(
        sent["focusBoundMs"].as_u64().map(u128::from),
        Some(FOCUS_AFTER_TAP.as_millis())
    );
    assert_eq!(sent.get("focusRect"), None);
    assert_eq!(read.read_outcome, "matched");
    assert_eq!(read.focus_judged.as_deref(), Some("in"));
}

#[tokio::test]
async fn focus_outside_the_tap_is_a_structured_failure_and_never_retries_typing() {
    const STORED: &str = "saved-credential-marker";
    const TYPED: &str = "request-text-marker";
    const READS: &str = "request-reads-marker";
    let fields = json!([{
        "rawType": "textField", "identifier": "saved",
        "value": format!("{STORED} {TYPED} {READS}"),
        "bounds": {"x": 10, "y": 50, "w": 200, "h": 50},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true, "children": [],
    }]);
    for (takes_text, cause, secret, occurrences) in [
        (false, "flow", false, 1),
        (false, "flow", true, 0),
        (true, "unknown", false, 1),
        (true, "unknown", true, 0),
    ] {
        let (session, asked) = session_on_screen(
            json!({
                "ok": false, "error": "focus_not_in_target", "tappedTakesText": takes_text,
                "focused": {"identifier": "other-field", "type": "textField", "frame": [10, 20, 100, 50]},
                "waitedMs": 6000,
            }),
            fields.clone(),
        ).await;
        let err = session
            .input_text(
                TYPED.into(),
                Some(READS.into()),
                secret,
                Some("email".into()),
                None,
            )
            .await
            .expect_err("the runner refused to type");
        let (detail, hint) = failure(err, "ELEMENT_NOT_FOUND", cause);
        assert!(detail.contains("other-field"), "{detail}");
        assert!(detail.contains("email"), "{detail}");
        let hint = hint.expect("the focus refusal offers a hint");
        assert!(
            hint.contains(if takes_text {
                "tap was delivered"
            } else {
                "name the field itself"
            }),
            "{hint}"
        );
        for option in ["force-key-events", "force_key_events"] {
            for said in [&hint, &detail] {
                assert!(
                    !said.contains(option),
                    "a binding has no such option: {said}"
                );
            }
        }
        for text in [STORED, TYPED, READS] {
            assert_eq!(detail.matches(text).count(), occurrences, "{detail}");
            assert_eq!(hint.matches(text).count(), 0, "{hint}");
        }
        assert_one_tree_after_input(&asked);
    }
}

fn assert_one_tree_after_input(asked: &Asked) {
    let methods = asked.methods();
    let relevant: Vec<_> = methods
        .iter()
        .filter(|method| *method == "POST /input-text" || *method == "GET /tree")
        .map(String::as_str)
        .collect();
    assert_eq!(relevant, ["POST /input-text", "GET /tree"], "{methods:?}");
}

#[tokio::test]
async fn an_unasked_focus_is_not_reported_and_a_tap_with_no_identifier_types_nothing() {
    let (session, asked) = session_on(matched()).await;
    let read = session
        .input_text("hello".into(), None, false, None, None)
        .await
        .expect("typed into the focused field");
    let sent = sent_input(&asked);
    assert_eq!(sent.get("tapped"), None);
    assert_eq!(sent.get("focusBoundMs"), None);
    assert_eq!(read.focus_judged, None);
    assert_eq!(read.warning, None);

    let (session, asked) = session_on(matched()).await;
    let opened = asked.methods();
    let err = session
        .input_text("hello".into(), None, false, Some(String::new()), None)
        .await
        .expect_err("nothing names the field");
    let (detail, hint) = failure(err, "ELEMENT_NOT_FOUND", "flow");
    assert!(detail.contains("has no identifier"), "{detail}");
    assert!(detail.contains("use inputText"), "{detail}");
    assert_eq!(hint, None);
    assert_eq!(asked.methods(), opened);
}

#[tokio::test]
async fn a_fill_names_its_field_passes_what_was_asked_and_returns_the_reading() {
    let mut reading = matched();
    reading["beforeLength"] = json!(7);
    reading["focusJudged"] = json!("in");
    for secret in [false, true] {
        let (session, asked) = session_answering("/fill", reading.clone(), json!([])).await;
        let read = session
            .fill(
                "hello".into(),
                "email".into(),
                Some("HELLO".into()),
                secret,
                None,
            )
            .await
            .expect("filled");
        assert_eq!(read.read_outcome, "matched");
        assert_eq!((read.before_chars, read.after_chars), (Some(7), Some(5)));
        assert_eq!(read.focus_judged.as_deref(), Some("in"));
        let log = asked.lock().expect("request log");
        let (path, sent) = log.last().expect("a request");
        assert_eq!(path, "/fill");
        assert_eq!(sent["text"], "hello");
        assert_eq!(sent["tapped"], json!({"identifier": "email"}));
        assert_eq!(sent["reads"], "HELLO");
        assert_eq!(sent["clearFirst"], true);
        assert_eq!(
            sent.get("secret").and_then(Value::as_bool),
            secret.then_some(true)
        );
    }
}

#[tokio::test]
async fn a_refused_fill_keeps_its_code_and_hint_and_shows_no_secret() {
    const TYPED: &str = "request-text-marker";
    const READS: &str = "request-reads-marker";
    let refused = json!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": false,
        "focused": {"identifier": "other-field", "type": "textField", "frame": [10, 20, 100, 50]},
        "waitedMs": 6000,
    });
    let fields = json!([{
        "rawType": "textField", "identifier": "saved", "value": format!("{TYPED} {READS}"),
        "bounds": {"x": 10, "y": 50, "w": 200, "h": 50},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true, "children": [],
    }]);
    for (secret, occurrences) in [(false, 1), (true, 0)] {
        let (session, _) = session_answering("/fill", refused.clone(), fields.clone()).await;
        let err = session
            .fill(
                TYPED.into(),
                "email".into(),
                Some(READS.into()),
                secret,
                None,
            )
            .await
            .expect_err("the runner refused to type");
        let (detail, hint) = failure(err, "ELEMENT_NOT_FOUND", "flow");
        assert!(detail.contains("email"), "{detail}");
        let hint = hint.expect("the focus refusal offers a hint");
        assert!(hint.contains("tap it and call inputText"), "{hint}");
        // what a fill types is masked on the listed screen, secret or not
        assert_eq!(detail.matches(TYPED).count(), 0, "{detail}");
        assert_eq!(detail.matches(READS).count(), occurrences, "{detail}");
    }

    let (session, asked) = session_answering("/fill", matched(), json!([])).await;
    let opened = asked.methods();
    let err = session
        .fill("hello".into(), String::new(), None, false, None)
        .await
        .expect_err("nothing names the field");
    let (detail, _) = failure(err, "ELEMENT_NOT_FOUND", "flow");
    assert!(detail.contains("has no identifier"), "{detail}");
    assert_eq!(asked.methods(), opened);
}

#[tokio::test]
async fn a_secret_in_the_name_of_what_held_the_focus_is_not_said() {
    const SECRET: &str = "hunter2-marker";
    let refusal = json!({
        "ok": false, "error": "focus_not_in_target", "tappedTakesText": true, "waitedMs": 6000,
        "focused": {"identifier": SECRET, "type": "searchField", "frame": [0.0, 0.0, 1.0, 1.0]},
    });
    let mut walked = 0;
    for route in ["/input-text", "/fill"] {
        let (session, _) = session_answering(route, refusal.clone(), json!([])).await;
        let (text, id) = (SECRET.to_string(), "email".to_string());
        let out = match route {
            "/fill" => session.fill(text, id, None, true, None).await,
            _ => session.input_text(text, None, true, Some(id), None).await,
        };
        let err = out.expect_err("the runner refused to type");
        let (detail, hint) = failure(err, "ELEMENT_NOT_FOUND", "unknown");
        let shown = format!("{detail} {hint:?}");
        assert!(!shown.contains(SECRET), "{route}: {shown}");
        assert!(detail.contains("searchField \"***\""), "{route}: {detail}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

/// A node as a runner sends it: the library fills in the role.
fn node(raw_type: &str, identifier: &str, label: &str) -> Value {
    json!({
        "rawType": raw_type, "identifier": identifier, "label": label,
        "bounds": {"x": 20, "y": 100, "w": 200, "h": 40},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true, "children": [],
    })
}

/// What a fill by `selector` is told on the tree the library reads of a frame
/// "a", its nameless input and another row's `field` "a".
async fn identifier_for(field: &str, selector: &str) -> Result<Option<String>, DriveError> {
    let screen = json!({
        "rawType": "application", "bounds": {"x": 0, "y": 0, "w": 390, "h": 844},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": [
            node("other", "a", "Pears"), node("textField", "", ""), node(field, "a", "Apples"),
        ],
    });
    let (port, _) = plain_runner::runner(
        &[("/tree", Answer::new("200 OK", screen.to_string()))],
        Answer::new("404 Not Found", ""),
    );
    let tree = SmixDriver::new(port).tree(None).await.expect("a tree");
    fill_identifier(tree, selector.into(), false)
}

#[tokio::test]
async fn a_frame_whose_identifier_another_rows_field_has_gets_no_identifier_to_fill_by() {
    let err = identifier_for("textField", r#"{"label":"Pears"}"#)
        .await
        .expect_err("not a field");
    let (detail, hint) = failure(err, "ELEMENT_NOT_FOUND", "flow");
    assert!(detail.contains("Nothing was tapped or typed"), "{detail}");
    assert_eq!(
        hint.as_deref(),
        Some(
            "give the text field an identifier that no other element carries, and fill by that \
             identifier"
        )
    );
}

#[tokio::test]
async fn a_text_view_in_the_tree_the_library_answers_counts_as_a_field() {
    let by_label = identifier_for("textView", r#"{"label":"Apples"}"#).await;
    assert_eq!(by_label.expect("a field"), Some("a".to_string()));
    let missed = identifier_for("textView", r#"{"id":"b"}"#).await;
    assert_eq!(missed.expect("a miss is no failure"), None);
}

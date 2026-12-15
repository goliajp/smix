use std::sync::Arc;

use serde_json::{Value, json};
use smix_driver::looked::FOCUS_AFTER_TAP;
use smix_ffi::driving::{DriveError, SmixDriver, SmixSession};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::{Answer, Asked};

async fn session_on(reading: Value) -> (Arc<SmixSession>, Asked) {
    session_on_screen(reading, json!([])).await
}

async fn session_on_screen(reading: Value, children: Value) -> (Arc<SmixSession>, Asked) {
    let (port, asked) = plain_runner::runner(
        &[
            (
                "/session/open",
                Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
            ),
            ("/input-text", Answer::new("200 OK", reading.to_string())),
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
async fn unasked_and_nameless_taps_send_no_identity_and_report_different_focus_facts() {
    for (id, judged) in [(None, None), (Some(""), Some("tappedNotSent"))] {
        let (session, asked) = session_on(matched()).await;
        let read = session
            .input_text("hello".into(), None, false, id.map(str::to_owned), None)
            .await
            .expect("typed into the focused field");
        let sent = sent_input(&asked);
        assert_eq!(sent.get("tapped"), None);
        assert_eq!(sent.get("focusBoundMs"), None);
        assert_eq!(read.focus_judged.as_deref(), judged);
        if id.is_some() {
            let warning = read
                .warning
                .expect("a nameless tap explains the unchecked focus");
            assert!(warning.contains(r#"id="""#), "{warning}");
            assert!(
                warning.contains("no identifier, no label and no words"),
                "{warning}"
            );
        } else {
            assert_eq!(read.warning, None);
        }
    }
}

//! A typing request after a tap names what the tap hit (`tapped`) and how
//! long the runner may wait for the focus to arrive in it
//! (`focusBoundMs`): both keys or neither, on every typing route.

use smix_runner_client::route_limits::ANDROID_FOCUS_SETTLE_MS;
use smix_runner_client::{HttpRunnerClient, ReadBounds, RunnerTransportError};
use smix_runner_wire::typed::{Tapped, TypedAsk};
use smix_selector::{Selector, True};

use crate::plain_runner::{Answer, runner};

const BOUNDS: ReadBounds = ReadBounds::OF_THE_TABLE;

fn answering() -> (HttpRunnerClient, crate::plain_runner::Asked) {
    let ok = Answer::new(
        "200 OK",
        r#"{"ok":true,"status":"ok","readOutcome":"matched","held":0,"heldLength":3}"#,
    );
    let (port, asked) = runner(
        &[
            ("/fill", ok.clone()),
            ("/clear", ok.clone()),
            ("/input-text", ok.clone()),
            ("/clear-text", ok),
        ],
        Answer::new("404 Not Found", ""),
    );
    (HttpRunnerClient::new(port), asked)
}

fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

async fn send_all(client: &HttpRunnerClient, tapped: Option<&Tapped>) {
    let ask = TypedAsk::default();
    let rect = (0.1, 0.2, 0.5, 0.1);
    client
        .fill_paced(&focused(), "abc", &ask, &BOUNDS, None, false, 10, tapped)
        .await
        .expect("/fill");
    client
        .clear(&focused(), &ask, &BOUNDS, None, tapped)
        .await
        .expect("/clear");
    client
        .input_text("abc", &ask, &BOUNDS, tapped)
        .await
        .expect("/input-text");
    client
        .input_text_in("abc", rect, &ask, &BOUNDS, tapped)
        .await
        .expect("/input-text in");
    client
        .clear_text_in(rect, &ask, &BOUNDS, tapped)
        .await
        .expect("/clear-text in");
}

#[tokio::test]
async fn every_typing_request_after_a_tap_names_it_with_its_bound_and_none_without() {
    let by_id = Tapped::of("email", "", None).expect("an identifier");
    let (client, asked) = answering();
    send_all(&client, Some(&by_id)).await;
    let with: Vec<serde_json::Value> = asked
        .lock()
        .expect("log")
        .iter()
        .map(|(_, b)| b.clone())
        .collect();
    assert_eq!(with.len(), 5);
    for body in &with {
        assert_eq!(
            body["tapped"],
            serde_json::json!({"identifier": "email"}),
            "{body}"
        );
        assert_eq!(body["focusBoundMs"], ANDROID_FOCUS_SETTLE_MS, "{body}");
    }

    let by_words = Tapped::of("", "", Some("Email")).expect("words");
    let (client, asked) = answering();
    send_all(&client, Some(&by_words)).await;
    for (_, body) in asked.lock().expect("log").iter() {
        assert_eq!(
            body["tapped"],
            serde_json::json!({"text": "Email"}),
            "{body}"
        );
    }

    let (client, asked) = answering();
    send_all(&client, None).await;
    let without = asked.lock().expect("log").clone();
    assert_eq!(without.len(), 5);
    for (_, body) in &without {
        let keys = body.as_object().expect("an object");
        assert!(
            !keys.contains_key("tapped") && !keys.contains_key("focusBoundMs"),
            "{body}"
        );
        assert!(!keys.contains_key("type"), "{body}");
    }
    let with_budget = |index: usize| with[index]["budgetMs"].as_u64().expect("input budget");
    let without_budget =
        |index: usize| without[index].1["budgetMs"].as_u64().expect("input budget");
    assert_eq!(without[2].0, "/input-text");
    assert_eq!(without[3].0, "/input-text");
    assert_eq!(with_budget(2), without_budget(2) + ANDROID_FOCUS_SETTLE_MS);
    assert_eq!(with_budget(3), without_budget(3));
    assert_eq!(Tapped::of("", "", None), None);
}

#[tokio::test]
async fn clear_text_in_keeps_field_answers_and_refuses_the_other_two() {
    use serde_json::json;

    let bodies = [
        json!({"ok": true, "status": "ok", "held": 0}),
        json!({"ok": false, "error": "field_not_empty", "held": 4}),
        json!({"ok": false, "error": "focus_not_in_target",
            "focused": {"identifier": "other", "type": "textField", "frame": [10, 20, 100, 50]}}),
        json!({"ok": false, "status": "no_focused_field"}),
        json!({"ok": false}),
    ];
    let routes: Vec<_> = bodies
        .into_iter()
        .map(|body| ("/clear-text", Answer::new("200 OK", body.to_string())))
        .collect();
    let (port, asked) = runner(&routes, Answer::new("404 Not Found", ""));
    let client = HttpRunnerClient::new(port);
    let by_words = Tapped::of("", "", Some("Email")).unwrap();
    let mut results = Vec::new();
    for _ in 0..routes.len() {
        results.push(
            client
                .clear_text_in(
                    (0.1, 0.2, 0.5, 0.1),
                    &TypedAsk::default(),
                    &BOUNDS,
                    Some(&by_words),
                )
                .await,
        );
    }
    let [clear, full, outside, missing, refused] = results.as_slice() else {
        panic!("expected five answers: {results:?}");
    };
    assert_eq!(clear.as_ref().unwrap().held, Some(0));
    assert_eq!(
        full.as_ref().unwrap().error.as_deref(),
        Some("field_not_empty")
    );
    let outside = outside.as_ref().unwrap();
    assert_eq!(outside.error.as_deref(), Some("focus_not_in_target"));
    assert_eq!(
        outside.focused.as_ref().unwrap().frame,
        Some([10.0, 20.0, 100.0, 50.0])
    );
    assert!(
        matches!(missing, Err(RunnerTransportError::RefusedNaming { kind, .. }) if kind == "no_focused_field"),
        "{missing:?}"
    );
    assert!(
        matches!(refused, Err(RunnerTransportError::Refused { .. })),
        "{refused:?}"
    );
    let requests = asked.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (p, body) in requests.iter() {
        assert_eq!(p, "/clear-text");
        assert_eq!(body["tapped"], json!({"text":"Email"}));
        assert_eq!(body["focusBoundMs"], ANDROID_FOCUS_SETTLE_MS);
        assert_eq!(body["focusRect"], json!([0.1, 0.2, 0.5, 0.1]));
    }
}

//! A typing request after a tap names what the tap hit (`tapped`) and how
//! long the runner may wait for the focus to arrive in it
//! (`focusBoundMs`): both keys or neither, on every typing route.

use smix_runner_client::route_limits::ANDROID_FOCUS_SETTLE_MS;
use smix_runner_client::{HttpRunnerClient, ReadBounds};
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
    assert_eq!(Tapped::of("", "", None), None);
}

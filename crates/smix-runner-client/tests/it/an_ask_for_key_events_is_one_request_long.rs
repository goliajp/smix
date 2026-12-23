//! `TypedAsk::key_events` puts `Input-Dispatch-Mode: key-events` on the
//! request it is given to; the next request has the client's own mode.

use smix_runner_client::typed_answer::{FOCUS_NOT_SEEN, TypedAnswer};
use smix_runner_client::{HttpRunnerClient, InputDispatchMode, ReadBounds};
use smix_runner_wire::typed::TypedAsk;
use smix_selector::{Selector, True};

use crate::plain_runner::{Answer, runner};

const ROUTES: [&str; 4] = ["/fill", "/clear", "/input-text", "/clear-text"];

async fn send(client: &HttpRunnerClient, route: &str, ask: &TypedAsk) {
    let bounds = &ReadBounds::OF_THE_TABLE;
    let focused = Selector::Focused {
        focused: True(true),
    };
    match route {
        "/fill" => {
            client
                .fill_paced(&focused, "abc", ask, bounds, None, false, 10, None)
                .await
        }
        "/clear" => client.clear(&focused, ask, bounds, None, None).await,
        "/input-text" => client.input_text("abc", ask, bounds, None).await,
        "/clear-text" => client.clear_text(ask, bounds, None, false).await,
        _ => unreachable!("{route}"),
    }
    .unwrap_or_else(|e| panic!("{route}: {e}"));
}

#[tokio::test]
async fn the_header_is_on_the_request_that_asked_and_not_on_the_next() {
    let forced = TypedAsk {
        key_events: true,
        ..TypedAsk::default()
    };
    let plain = TypedAsk::default();
    for route in ROUTES {
        for usual in [None, Some("a11y")] {
            let ok = Answer::new("200 OK", r#"{"ok":true,"status":"ok","held":0}"#);
            let (port, asked) = runner(&[(route, ok)], Answer::new("404 Not Found", ""));
            let mut client = HttpRunnerClient::new(port);
            if usual.is_some() {
                client.set_input_dispatch_mode(InputDispatchMode::A11y);
            }
            for ask in [&plain, &forced, &plain] {
                send(&client, route, ask).await;
            }
            let own = usual.map(str::to_string);
            assert_eq!(
                asked.modes(),
                [own.clone(), Some("key-events".to_string()), own],
                "{route}, client {usual:?}"
            );
            let bodies = asked.lock().unwrap().clone();
            assert_eq!(bodies.len(), 3);
            assert_eq!(
                bodies[0], bodies[1],
                "{route}: the ask is no key of the body"
            );
        }
    }
}

#[test]
fn an_answer_carries_what_was_seen_and_sent_when_the_runner_says_it() {
    let refused: TypedAnswer = serde_json::from_value(serde_json::json!({
        "ok": false, "error": "focus_not_seen", "tappedSeen": false, "waitedMs": 6000,
        "chunksSent": 2, "deletes": 0
    }))
    .unwrap();
    assert_eq!(refused.error.as_deref(), Some(FOCUS_NOT_SEEN));
    assert_eq!(refused.tapped_seen, Some(false));
    assert_eq!((refused.chunks_sent, refused.deletes), (Some(2), Some(0)));
    let older: TypedAnswer = serde_json::from_str(r#"{"ok":true}"#).unwrap();
    assert_eq!(
        (older.tapped_seen, older.chunks_sent, older.deletes),
        (None, None, None)
    );
}

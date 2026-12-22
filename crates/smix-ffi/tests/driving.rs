//! The driving surface, checked against real HTTP.
//!
//! Every one of the three published SDKs tested its HTTP layer against an
//! injected mock, which proved the SDK agreed with itself and let a wire no
//! runner serves ship to three registries. So these go through wiremock: real
//! bytes, real sockets, and assertions about what the runner receives.
//!
//! Two of the three exist to catch things a signature cannot show.

use std::sync::Arc;
use std::time::Duration;

use smix_ffi::driving::{DriveError, SmixDriver};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::{Answer, Asked};

/// A runner on a plain listener that opens a session, gives each listed
/// path its answer and any other path `otherwise`; a session on it, and
/// what the runner was asked.
async fn session_on(
    paths: &[(&str, Answer)],
    otherwise: Answer,
) -> (Arc<smix_ffi::driving::SmixSession>, Asked) {
    let mut all = vec![(
        "/session/open",
        Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
    )];
    all.extend(paths.iter().cloned());
    let (port, asked) = plain_runner::runner(&all, otherwise);
    let session = SmixDriver::new(port)
        .open_session("com.example.app".to_string(), None)
        .await
        .expect("session opens");
    (session, asked)
}

fn port_of(server: &MockServer) -> u16 {
    server.address().port()
}

/// The one that catches a UDL-declared async fn.
///
/// uniffi's UDL scaffolding never wraps the future in a tokio Compat — the
/// word `async_runtime` does not appear in uniffi_bindgen at all; only the
/// proc-macro export does it. The client is reqwest, so declared through UDL
/// this would panic when polled with no reactor, at runtime, with nothing to
/// catch it at compile time. A round trip that returns is the proof there is
/// a reactor under it.
#[tokio::test]
async fn a_call_reaches_the_runner_and_comes_back() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "rawType": "other",
            "identifier": "root",
            "bounds": {"x": 0.0, "y": 0.0, "w": 390.0, "h": 844.0},
            "enabled": true,
            "selected": false,
            "hasFocus": false,
            "visible": true,
            "children": [],
        })))
        .mount(&server)
        .await;

    let driver = SmixDriver::new(port_of(&server));
    let tree = driver.tree(None).await.expect("the round trip returns");
    let root: serde_json::Value = serde_json::from_str(&tree).expect("json");
    assert_eq!(root["identifier"], "root", "got: {tree}");
}

/// The one that catches a cancel that does not cancel.
///
/// uniffi 0.32.2 generates rust_future_cancel and neither the Swift nor the
/// Kotlin backend ever calls it, so Task.cancel() does nothing to a call in
/// flight. Cancellation is therefore explicit, and this holds it to meaning
/// what it says: the call ends because it was cancelled, while the server is
/// still holding the response.
#[tokio::test]
async fn cancel_ends_the_call_before_the_server_answers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(30)))
        .mount(&server)
        .await;

    let driver = SmixDriver::new(port_of(&server));
    let token = driver.cancel_token();
    let handle = {
        let driver = Arc::clone(&driver);
        let token = Arc::clone(&token);
        tokio::spawn(async move { driver.tree(Some(token)).await })
    };

    tokio::time::sleep(Duration::from_millis(100)).await;
    token.cancel();

    let started = std::time::Instant::now();
    let result = handle.await.expect("the task finishes");
    assert!(
        matches!(result, Err(DriveError::Cancelled)),
        "expected Cancelled, got {result:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "it ended, but by waiting rather than by being cancelled"
    );
}

/// The one that makes a missing session unwriteable rather than a 400.
///
/// /session/launch-app requires a session id, and the SDKs that could not
/// talk to the runner had no session concept at all. The handle carries it,
/// so there is no call to make without one — and the runner sees it.
#[tokio::test]
async fn launching_goes_through_a_session_and_the_runner_sees_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/session/open"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(r#"{"sessionId":"s-42","ok":true}"#),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/session/launch-app"))
        .and(wiremock::matchers::body_string_contains(
            r#""sessionId":"s-42""#,
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
        .mount(&server)
        .await;

    let driver = SmixDriver::new(port_of(&server));
    let session = driver
        .open_session("com.example.app".to_string(), None)
        .await
        .expect("session opens");
    assert_eq!(session.id(), "s-42");
    session
        .launch_app(None)
        .await
        .expect("launch carries the session the runner asked for");
}

/// tap_by_id, the replacement for the old absolute-pixel tap: the SDK
/// resolves a selector to an id and taps that, with no coordinate leaving
/// the process, and says how long the runner is to look for it.
#[tokio::test]
async fn tap_by_id_hits_the_runner() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/tap-by-id"))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "id": "btn-login",
            "lookBoundMs": 750
        })))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
        .expect(1)
        .mount(&server)
        .await;

    let session = open_session(&server).await;
    let hit = session
        .tap_by_id("btn-login".to_string(), 750, None)
        .await
        .expect("tap reaches the runner");
    assert!(hit, "the runner said it hit");
}

/// A runner whose last look saw the element and could not touch it fails the
/// tap with `NOT_VISIBLE`; nothing seen, or no word, answers false as before.
#[tokio::test]
async fn tap_by_id_reads_what_the_last_look_saw() {
    for (body, refused) in [
        (
            r#"{"ok":false,"lookedMs":5012,"seen":"not-hittable"}"#,
            Some(("NOT_VISIBLE", "not hittable after 5012 ms")),
        ),
        (
            r#"{"ok":false,"lookedMs":5012,"timeRanOut":true}"#,
            Some((
                "SCREEN_NOT_READ",
                "ran out after 5012 ms before a look was read",
            )),
        ),
        (r#"{"ok":false,"lookedMs":5012,"seen":"nothing"}"#, None),
        (
            r#"{"ok":false,"lookedMs":5012,"seen":"nothing","timeRanOut":true}"#,
            None,
        ),
        (r#"{"ok":false,"lookedMs":12}"#, None),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/tap-by-id"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;
        let session = open_session(&server).await;
        let tapped = session
            .tap_by_id("arrive-press".to_string(), 5000, None)
            .await;
        match (tapped, refused) {
            (Err(DriveError::Transport { code, detail, .. }), Some((want, said))) => {
                assert_eq!(code.as_deref(), Some(want), "{body}");
                assert!(detail.contains(said), "{detail}");
            }
            (Ok(false), None) => {}
            (other, _) => panic!("{body}: {other:?}"),
        }
    }
}

/// The acting methods that carry no structured payload beyond what the
/// method name implies, each proven to reach its route with the session.
#[tokio::test]
async fn the_acting_methods_reach_their_routes() {
    let server = MockServer::start().await;
    for route in ["/input-text", "/press-key"] {
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
            .mount(&server)
            .await;
    }

    let session = open_session(&server).await;
    session
        .input_text("hello".to_string(), None, false, None, None)
        .await
        .expect("input-text");
    session
        .press_key("return".to_string(), None)
        .await
        .expect("press-key");
}

/// A swipe's direction is the way the finger travels: each word goes out as
/// one coordinate swipe along the path the core function gives, never on
/// the route scrolling uses, where the same word means the opposite.
#[tokio::test]
async fn a_swipe_direction_is_sent_as_the_fingers_path() {
    // every route answers, so a swipe sent to the wrong one is read below
    // and not lost to a 404
    let (session, asked) = session_on(&[], Answer::new("200 OK", r#"{"ok":true}"#)).await;

    let invalid = session
        .swipe_once("UP".to_string(), None)
        .await
        .unwrap_err();
    assert!(
        matches!(invalid, DriveError::Transport { detail, .. } if detail == r#"unknown direction: "UP""#)
    );

    for direction in smix_input::SwipeDirection::ALL {
        session
            .swipe_once(direction.as_str().to_string(), None)
            .await
            .unwrap_or_else(|e| panic!("swipe {direction}: {e:?}"));
    }
    let sent: Vec<(String, serde_json::Value)> = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(route, _)| matches!(route.as_str(), "/swipe-once" | "/swipe-at-norm-coord"))
        .cloned()
        .collect();
    let expected: Vec<(String, serde_json::Value)> = smix_input::SwipeDirection::ALL
        .iter()
        .map(|d| {
            let (from, to) = d.finger_path();
            (
                "/swipe-at-norm-coord".to_string(),
                serde_json::json!({"fromNx": from.0, "fromNy": from.1, "toNx": to.0, "toNy": to.1}),
            )
        })
        .collect();
    assert_eq!(expected.len(), 4);
    assert_eq!(sent, expected);
    let swipes = asked.methods();
    let a_swipe = |m: &&String| m.ends_with("/swipe-once") || m.ends_with("/swipe-at-norm-coord");
    let swipes: Vec<&String> = swipes.iter().filter(a_swipe).collect();
    assert_eq!(swipes, ["POST /swipe-at-norm-coord"; 4]);
}

/// A key name the runner does not know is rejected here, before any HTTP —
/// the string boundary does not become a way to send nonsense downstream.
///
/// "Before any HTTP" is proven, not narrated: no `/press-key` mock is
/// mounted and the mock server verifies zero unexpected requests on
/// drop, so a version of `press_key` that POSTs first fails this test.
/// The error text is asserted too — a 404-shaped Transport error here
/// used to be indistinguishable from the local refusal.
#[tokio::test]
async fn an_unknown_key_is_refused_locally() {
    let server = MockServer::start().await;
    let session = open_session(&server).await;
    let err = session
        .press_key("banana".to_string(), None)
        .await
        .expect_err("no such key");
    let DriveError::Transport { detail, .. } = &err else {
        panic!("expected Transport, got {err:?}");
    };
    assert!(
        detail.contains("banana"),
        "refusal must name the bad key so the caller can fix it: {detail}"
    );
    assert!(
        !detail.contains("404") && !detail.contains("status"),
        "refusal happened over HTTP, not locally: {detail}"
    );
    server.verify().await;
}

/// Shared helper: open a session against a server that answers /session/open.
async fn open_session(server: &MockServer) -> Arc<smix_ffi::driving::SmixSession> {
    Mock::given(method("POST"))
        .and(path("/session/open"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(r#"{"sessionId":"s-1","ok":true}"#),
        )
        .mount(server)
        .await;
    SmixDriver::new(server.address().port())
        .open_session("com.example.app".to_string(), None)
        .await
        .expect("session opens")
}

/// An Apple TV's runner refuses a swipe by name, and the binding's error
/// names the key press to send through the session instead.
#[tokio::test]
async fn an_apple_tv_refuses_a_swipe_and_names_the_key_press() {
    use smix_input::tv_swipe::{SwipeEntry, UNSUPPORTED_ON_PLATFORM, remote_key};
    let refusal = serde_json::json!({
        "ok": false, "error": UNSUPPORTED_ON_PLATFORM, "saw": "an Apple TV has no touch screen"
    });
    let (session, _asked) = session_on(
        &[(
            "/swipe-at-norm-coord",
            Answer::new("200 OK", refusal.to_string()),
        )],
        Answer::new("404 Not Found", ""),
    )
    .await;
    let mut checked = 0;
    for direction in smix_input::SwipeDirection::ALL {
        let err = session
            .swipe_once(direction.as_str().to_string(), None)
            .await
            .expect_err("a television takes no swipe");
        let DriveError::Transport { detail, .. } = &err else {
            panic!("expected Transport, got {err:?}");
        };
        assert!(
            detail.contains("Apple TV") && detail.contains("tvOS"),
            "{detail}"
        );
        assert!(detail.contains(UNSUPPORTED_ON_PLATFORM), "{detail}");
        assert!(
            detail.contains(&SwipeEntry::Swift.press_key(remote_key(direction))),
            "swipe {direction}: {detail}"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
}

use std::time::{Duration, Instant};

use smix_sdk::{App, FailureCode, HttpRunnerClient, Modifiers, Selector, SimctlDriver, TargetLook};

use crate::plain_runner::{Answer, runner};
use crate::switch_injection::RecordingDevice;
use crate::tap_then_capture::tree_with_submit;

const UDID: &str = "00000000-0000-4000-8000-000000000056";

fn source() -> Selector {
    Selector::Id {
        id: "fixture-submit".into(),
        modifiers: Modifiers::default(),
    }
}

fn tree(show_source: bool) -> Answer {
    let mut tree = tree_with_submit();
    if show_source {
        tree.children[0].value = Some("text to copy".into());
    } else {
        tree.children.clear();
    }
    Answer::new("200 OK", serde_json::to_string(&tree).expect("a tree"))
}

fn app(port: u16, device: RecordingDevice) -> App {
    let mut client = HttpRunnerClient::new(port);
    client.set_session_id("test-session");
    App::new_with(Box::new(SimctlDriver::new(client)), Box::new(device)).with_udid(UDID)
}

#[tokio::test]
async fn copy_text_from_copies_the_source_that_arrives_at_the_third_look() {
    let (port, asked) = runner(
        &[
            ("/tree", tree(false)),
            ("/tree", tree(false)),
            ("/tree", tree(true)),
            ("/find", Answer::new("200 OK", r#"{"found":true}"#)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let (device, calls) = RecordingDevice::new();
    app(port, device)
        .copy_text_from(&source(), TargetLook::usual())
        .await
        .expect("the source arrives at the third look");
    let methods = asked.methods();
    assert_eq!(methods.len(), 7, "{methods:?}");
    assert_eq!(methods[6], "POST /find");
    for look in methods[..6].as_chunks::<2>().0 {
        assert!(look.iter().any(|m| m == "GET /tree"), "{look:?}");
        assert!(look.iter().any(|m| m == "GET /probe/tree"), "{look:?}");
    }
    assert_eq!(
        *calls.lock().expect("device calls"),
        [format!("pasteboard_set {UDID} text to copy")]
    );
}

#[tokio::test]
async fn copy_text_from_reports_not_found_after_its_usual_bound() {
    let (port, asked) = runner(&[("/tree", tree(false))], Answer::new("404 Not Found", ""));
    let (device, calls) = RecordingDevice::new();
    let app = app(port, device);
    let selector = source();
    let began = Instant::now();
    let e = tokio::time::timeout(
        Duration::from_millis(5500),
        app.copy_text_from(&selector, TargetLook::usual()),
    )
    .await
    .expect("copy should stop looking by 5.5 seconds")
    .expect_err("the source never arrives");
    assert_eq!(e.code, FailureCode::ElementNotFound, "{e:?}");
    assert_eq!(e.cause, FailureCode::ElementNotFound.usual_cause());
    assert_eq!(e.selector, Some(selector));
    assert_eq!(
        e.message,
        "copy_text_from: no element matched — { id=\"fixture-submit\" }"
    );
    let methods = asked.methods();
    assert!(
        methods.iter().filter(|&m| m == "GET /tree").count() >= 2,
        "{methods:?}"
    );
    assert!(
        began.elapsed() >= TargetLook::usual(),
        "{:?}",
        began.elapsed()
    );
    assert!(calls.lock().expect("device calls").is_empty());
}

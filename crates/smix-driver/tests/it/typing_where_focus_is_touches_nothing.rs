//! Clearing or typing into the field that holds focus takes no aiming.
//! A tap at the centre of a field once pressed the consumer's number-pad
//! key and added a digit before the reset code was typed.

use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_screen::Rect;
use smix_selector::{Selector, True};

use super::a_fill_whose_field_is_absent_types_nothing::{Runner, base, ios, node, ok_body};
use crate::plain_runner::{Answer, runner};

fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

fn runner_with_a_focused_field() -> Runner {
    let field_bounds = Rect {
        x: 40.0,
        y: 200.0,
        w: 300.0,
        h: 44.0,
    };
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        w: 390.0,
        h: 844.0,
    };
    let mut field = node(Some("Email"), "textField", field_bounds, vec![]);
    field.has_focus = true;
    let tree = node(None, "application", screen, vec![field]);
    let tap = serde_json::json!({
        "ok": true,
        "chain": [{"identifier": "", "label": "Email", "frame": field_bounds}]
    });
    runner(
        &[
            (
                "/tree",
                Answer::new("200 OK", serde_json::to_string(&tree).expect("a tree")),
            ),
            (
                "/display",
                Answer::new(
                    "200 OK",
                    r#"{"width":390,"height":844,"pixelsPerPoint":1.0}"#,
                ),
            ),
            ("/tap-at-norm-coord", Answer::new("200 OK", tap.to_string())),
            ("/clear", ok_body()),
            (
                "/clear-text",
                Answer::new("200 OK", r#"{"ok":true,"status":"ok"}"#),
            ),
        ],
        Answer::new("404 Not Found", ""),
    )
}

#[tokio::test]
async fn an_untargeted_fill_sends_the_text_and_touches_nothing() {
    let (port, asked) = runner(
        &[(
            "/input-text",
            Answer::new("200 OK", r#"{"ok":true,"status":"ok"}"#),
        )],
        Answer::new("404 Not Found", ""),
    );
    AndroidDriver::new(HttpRunnerClient::new(port))
        .fill(
            &focused(),
            "123456",
            &smix_driver::TypedAsk::default(),
            None,
            false,
        )
        .await
        .expect("typing where focus is needs nothing but /input-text");
    assert_eq!(asked.methods(), ["POST /input-text"]);
}

#[tokio::test]
async fn an_ios_clear_of_focus_just_sends_clear() {
    let server = runner_with_a_focused_field();
    let mut driver = ios(&server);
    driver.set_settle(Settle::new(std::time::Duration::ZERO, 1));
    driver
        .clear(
            &focused(),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect("cleared");
    assert_eq!(server.1.methods(), ["POST /clear"]);
    // the focused selector, and the bounds of the reads of the cleared field
    use smix_runner_client::route_limits::{
        CLEAR_BOUND_MS, TYPED_READ_BOUND_MS, TYPED_READ_REST_MS,
    };
    assert_eq!(
        server.1.lock().expect("log")[0].1,
        serde_json::json!({"selector": focused(), "readIntervalMs": TYPED_READ_REST_MS,
            "readBoundMs": TYPED_READ_BOUND_MS, "clearBoundMs": CLEAR_BOUND_MS})
    );
}

#[tokio::test]
async fn an_android_clear_of_focus_just_sends_clear_text() {
    let server = runner_with_a_focused_field();
    let mut driver = AndroidDriver::new(HttpRunnerClient::with_base(base(&server)));
    driver.set_settle(Settle::new(std::time::Duration::ZERO, 1));
    driver
        .clear(
            &focused(),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect("cleared");
    assert_eq!(server.1.methods(), ["POST /clear-text"]);
    // the bound of the reads of the cleared field, and nothing that names a field
    assert_eq!(
        server.1.lock().expect("log")[0].1,
        serde_json::json!({"clearBoundMs": smix_runner_client::route_limits::CLEAR_BOUND_MS})
    );
}

//! One step of a bare scroll goes out on `/scroll-screen` from both
//! drivers.

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver};
use smix_input::SwipeDirection;

use crate::plain_runner::{Answer, runner};

const ROUTE: &str = "/scroll-screen";

pub fn drivers(port: u16) -> [(&'static str, Box<dyn Driver>); 2] {
    let client = || HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    [
        ("ios", Box::new(SimctlDriver::new(client()))),
        ("android", Box::new(AndroidDriver::new(client()))),
    ]
}

#[tokio::test]
async fn both_drivers_send_where_the_scroll_looks_and_the_finger_s_path() {
    let (port, asked) = runner(&[], Answer::new("200 OK", r#"{"ok":true}"#));
    for (platform, driver) in drivers(port) {
        let sent = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await;
        assert!(sent.is_ok(), "{platform}: {sent:?}");
    }
    let post = format!("POST {ROUTE}");
    assert_eq!(asked.methods(), [post.clone(), post]);
    let asked = asked.lock().expect("log").clone();
    let one = (
        ROUTE.to_string(),
        serde_json::json!({
            "direction": "down", "fromNx": 0.5, "fromNy": 0.7, "toNx": 0.5, "toNy": 0.3
        }),
    );
    assert_eq!(asked, vec![one.clone(), one]);
}

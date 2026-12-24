//! A runner without `/keyboard-state` can be replaced by one that has it
//! while a driver holds the port: the driver asks again after a while, and
//! not at every key before that.

use std::sync::Arc;
use std::time::Duration;

use smix_driver::binding::BindingDriver;
use smix_driver::{Driver, HostKeys};
use smix_input::KeyName;

use super::a_key_goes_where_the_keyboard_state_says::{
    Pressed, Recorded, UDID, device, no_keys, pressed_ok, state,
};
use crate::plain_runner::{Answer, Asked};

fn older_then_newer() -> [Answer; 2] {
    [
        Answer::new("404 Not Found", ""),
        state("connected", "simulator", None),
    ]
}

fn asks(asked: &Asked) -> usize {
    asked
        .targets()
        .iter()
        .filter(|t| t.starts_with("GET /keyboard-state"))
        .count()
}

#[tokio::test]
async fn a_runner_that_had_no_keyboard_state_is_asked_again() {
    let (driver, asked, host) = device(&older_then_newer(), Pressed::default());
    let driver = driver.with_keyboard_state_asked_again_after(Duration::ZERO);
    for _ in 0..2 {
        Driver::press_key(&driver, KeyName::Return)
            .await
            .expect("pressed");
    }
    assert_eq!(asks(&asked), 2, "{:?}", asked.targets());
    assert_eq!(host.keys(), [(UDID.to_string(), "return".to_string())]);
}

#[tokio::test]
async fn before_the_time_has_passed_it_is_not_asked() {
    let (driver, asked, host) = device(&older_then_newer(), Pressed::default());
    let driver = driver.with_keyboard_state_asked_again_after(Duration::from_secs(3600));
    for _ in 0..2 {
        Driver::press_key(&driver, KeyName::Return)
            .await
            .expect("pressed");
    }
    assert_eq!(asks(&asked), 1, "{:?}", asked.targets());
    assert_eq!(host.keys(), no_keys());
}

#[tokio::test]
async fn a_session_of_the_binding_asks_again_after_the_time_its_driver_was_given() {
    let [older, newer] = older_then_newer();
    let opened = Answer::new("200 OK", r#"{"sessionId":"s-1","openedAtMs":1}"#);
    let (port, asked) = crate::plain_runner::runner(
        &[
            ("/keyboard-state", older),
            ("/keyboard-state", newer),
            ("/press-key", pressed_ok()),
            ("/session/open", opened),
        ],
        Answer::new("404 Not Found", ""),
    );
    let host = Arc::new(Pressed::default());
    let session = BindingDriver::new(port)
        .with_host_keys(Arc::clone(&host) as Arc<dyn HostKeys>)
        .with_keyboard_record(Arc::new(Recorded(Ok(true))))
        .with_keyboard_state_asked_again_after(Duration::ZERO)
        .open_session("com.example.app".into())
        .await
        .expect("a session");
    for _ in 0..2 {
        session
            .driver()
            .press_key(KeyName::Return)
            .await
            .expect("pressed");
    }
    assert_eq!(asks(&asked), 2, "{:?}", asked.targets());
    assert_eq!(host.keys(), [(UDID.to_string(), "return".to_string())]);
}

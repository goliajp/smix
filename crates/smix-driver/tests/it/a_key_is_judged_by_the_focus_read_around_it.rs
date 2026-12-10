//! What is read around a key: the focused element, only for a caller that
//! judges the key by it, and never at the price of the key itself. A key
//! nobody judges asks the runner for no snapshot; a read that fails after
//! the key is said, and the key is not an error for it.

use std::sync::Arc;

use smix_driver::binding::BindingDriver;
use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, Driver, HostKeys, HttpRunnerClient, KeyPressed, SimctlDriver};
use smix_input::KeyName;
use smix_runner_client::KeyboardState;

use super::a_key_goes_where_the_keyboard_state_says::{
    NoneSet, Pressed, Recorded, UDID, device, device_unset, key, no_keys, pressed_ok, state,
};
use crate::plain_runner::Answer;

/// A runner answering `/keyboard-state` with a simulator that has no
/// keyboard connected and `/press-key` with ok: its port and what it was asked.
fn recorded() -> (u16, crate::plain_runner::Asked) {
    let state = serde_json::json!({
        "ok": true, "hardwareKeyboard": "not-connected", "device": "simulator", "udid": UDID,
        "focused": null, "focusRead": true,
    });
    crate::plain_runner::runner(
        &[
            ("/keyboard-state", Answer::new("200 OK", state.to_string())),
            ("/press-key", Answer::new("200 OK", r#"{"ok":true}"#)),
        ],
        Answer::new("404 Not Found", ""),
    )
}

/// What `pressKey: enter` cost before a keyboard could be set: one request.
#[tokio::test]
async fn where_no_keyboard_was_set_a_key_nobody_judges_costs_one_request() {
    for key in [
        KeyName::Return,
        KeyName::Space,
        KeyName::Delete,
        KeyName::Tab,
    ] {
        let (port, asked) = recorded();
        let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
            "http://127.0.0.1:{port}"
        )))
        .with_keyboard_record(Arc::new(NoneSet));
        Driver::press_key(&driver, key).await.expect("pressed");
        assert_eq!(asked.targets(), ["POST /press-key"], "the trait's {key:?}");

        let (port, asked) = recorded();
        BindingDriver::new(port)
            .with_keyboard_record(Arc::new(NoneSet))
            .press_key(key)
            .await
            .expect("pressed");
        assert_eq!(
            asked.targets(),
            ["POST /press-key"],
            "the binding's {key:?}"
        );
    }
    // a combination has no key the runner presses: it still asks, and is refused
    let (port, asked) = recorded();
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
    .with_keyboard_record(Arc::new(NoneSet));
    driver
        .press_key_combo(&"shift+tab".parse().expect("a combination"))
        .await
        .expect_err("no combination without a keyboard");
    assert_eq!(asked.targets(), ["GET /keyboard-state?focused=skip"]);
}

#[tokio::test]
async fn a_key_nobody_judges_asks_for_no_focus_and_a_judged_one_reads_it_twice() {
    let mut paths = 0;
    let (port, asked) = recorded();
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
    .with_keyboard_record(Arc::new(Recorded(Ok(false))));
    Driver::press_key(&driver, KeyName::Return)
        .await
        .expect("pressed");
    assert_eq!(
        asked.targets(),
        ["GET /keyboard-state?focused=skip", "POST /press-key"],
        "the trait's key"
    );
    paths += 1;

    let (port, asked) = recorded();
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
    .with_keyboard_record(Arc::new(Recorded(Ok(false))));
    driver
        .press_key_combo(&"shift+tab".parse().expect("a combination"))
        .await
        .expect_err("no combination without a keyboard");
    assert_eq!(
        asked.targets(),
        ["GET /keyboard-state?focused=skip"],
        "the trait's combination"
    );
    paths += 1;

    let (port, asked) = recorded();
    BindingDriver::new(port)
        .with_keyboard_record(Arc::new(Recorded(Ok(false))))
        .press_key(KeyName::Return)
        .await
        .expect("pressed");
    assert_eq!(
        asked.targets(),
        ["GET /keyboard-state?focused=skip", "POST /press-key"],
        "the binding's key"
    );
    paths += 1;

    let (port, asked) = recorded();
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
    .with_keyboard_record(Arc::new(Recorded(Ok(false))));
    driver
        .press_key_saying(&key(KeyName::Return), "return")
        .await
        .expect("pressed");
    // the focus this runner answers never moves, so the judged key is read
    // again for the whole bound: how often is asserted where time is
    let targets = asked.targets();
    assert_eq!(
        targets[..3],
        [
            "GET /keyboard-state",
            "POST /press-key",
            "GET /keyboard-state"
        ],
        "the judged key"
    );
    paths += 1;
    assert_eq!(paths, 4);
}

/// The reads of the keyboard state made after the key went out.
fn looks_after_the_key(asked: &crate::plain_runner::Asked) -> usize {
    let asked = asked.methods();
    let read = asked.iter().filter(|a| *a == "GET /keyboard-state").count();
    // one read is the one before the key
    read - 1
}

#[tokio::test]
async fn focus_that_moves_a_moment_after_the_key_is_read_again() {
    let (driver, asked, _) = device(
        &[
            state("connected", "simulator", Some("hk_one")),
            state("connected", "simulator", Some("hk_one")),
            state("connected", "simulator", Some("hk_two")),
        ],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect("pressed");
    assert_eq!(pressed.focus_moved(), Some(Ok(())));
    assert_eq!(looks_after_the_key(&asked), 2, "{:?}", asked.methods());
}

#[tokio::test]
async fn focus_that_never_moves_is_read_for_the_bound() {
    let (driver, asked, _) = device(
        &[state("connected", "simulator", Some("hk_one"))],
        Pressed::default(),
    );
    let began = std::time::Instant::now();
    let pressed = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect("pressed");
    let took = began.elapsed();
    let said = pressed
        .focus_moved()
        .expect("a state was read before")
        .expect_err("the focus stayed");
    let bound = smix_driver::looked::BOUND;
    assert!(
        said.contains(&format!("after looking for {} s", bound.as_secs())),
        "{said}"
    );
    assert!(
        took >= bound,
        "it says {bound:?} and returned after {took:?}"
    );
    assert!(
        looks_after_the_key(&asked) > 1,
        "one look after the key: {:?}",
        asked.methods()
    );
}

#[tokio::test]
async fn a_key_whose_read_afterwards_failed_was_still_pressed_once() {
    let (driver, asked, host) = device(
        &[
            state("connected", "simulator", Some("hk_one")),
            Answer::new(
                "500 Internal Server Error",
                r#"{"ok":false,"error":"keyboard_state_unreadable","saw":"no such symbol"}"#,
            ),
        ],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect("the key was sent: the failed read is not the key's failure");
    assert_eq!(host.keys(), [(UDID.to_string(), "tab".to_string())]);
    assert_eq!(pressed.sent_as, SentAs::HardwareKey);
    assert_eq!(pressed.after_state(), None);
    let AfterKey::Unread(why) = &pressed.after else {
        panic!("the read after the key failed, got {:?}", pressed.after);
    };
    assert!(why.contains("no such symbol"), "{why}");
    let said = pressed
        .focus_moved()
        .expect("a state was read before")
        .expect_err("nothing was read after");
    assert!(
        said.starts_with("the key was sent, and the keyboard state could not be read after it: "),
        "{said}"
    );
    assert!(said.contains("no such symbol"), "{said}");
    assert_eq!(
        asked.methods(),
        ["GET /keyboard-state", "GET /keyboard-state"]
    );
}

fn binding(
    states: &[Answer],
    set: bool,
) -> (BindingDriver, crate::plain_runner::Asked, Arc<Pressed>) {
    let paths: Vec<(&str, Answer)> = states
        .iter()
        .map(|s| ("/keyboard-state", s.clone()))
        .chain([("/press-key", pressed_ok())])
        .collect();
    let (port, asked) = crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""));
    let host = Arc::new(Pressed::default());
    let driver = BindingDriver::new(port)
        .with_host_keys(Arc::clone(&host) as Arc<dyn HostKeys>)
        .with_keyboard_record(Arc::new(Recorded(Ok(set))));
    (driver, asked, host)
}

#[tokio::test]
async fn the_binding_s_key_goes_where_the_keyboard_state_says() {
    let (driver, asked, host) = binding(&[state("connected", "simulator", None)], true);
    driver.press_key(KeyName::Tab).await.expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "tab".to_string())]);
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);

    let (driver, asked, host) = binding(&[state("not-connected", "simulator", None)], false);
    let failure = driver
        .press_key(KeyName::Tab)
        .await
        .expect_err("the software keyboard has no tab");
    assert!(
        failure.message.contains(&format!(
            "`smix sim settings --device {UDID} hardware-keyboard=on`"
        )),
        "{}",
        failure.message
    );
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

/// The Android runner answers a route it lacks with a 501: its keys go to
/// its own key route, and it is asked for a keyboard state once.
#[tokio::test]
async fn the_binding_s_key_on_an_android_runner_goes_to_its_key_route() {
    let (driver, asked, host) = binding(
        &[Answer::new(
            "501 Not Implemented",
            r#"{"error":"not_implemented","route":"/keyboard-state","method":"GET"}"#,
        )],
        true,
    );
    driver.press_key(KeyName::Tab).await.expect("pressed");
    driver.press_key(KeyName::Return).await.expect("pressed");
    assert_eq!(host.keys(), no_keys());
    assert_eq!(
        asked.methods(),
        ["GET /keyboard-state", "POST /press-key", "POST /press-key"]
    );
}

#[tokio::test]
async fn a_refusal_names_the_key_as_the_caller_typed_it() {
    let (driver, _asked, _host) = device_unset(
        &[state("not-connected", "simulator", None)],
        Pressed::default(),
    );
    let asked: KeyAsked = "cmd+a".parse().expect("a combination");
    assert_eq!(asked.to_string(), "meta+a");
    let failure = driver
        .press_key_saying(&asked, "cmd+a")
        .await
        .expect_err("no combination without a keyboard");
    assert!(
        failure.message.starts_with("pressing cmd+a: "),
        "{}",
        failure.message
    );
    assert!(
        failure.message.ends_with("and press cmd+a again."),
        "{}",
        failure.message
    );
    assert!(!failure.message.contains("meta"), "{}", failure.message);
}

fn read_state(focused: Option<(&str, &str)>, focus_read: bool) -> KeyboardState {
    let focused = focused
        .map(|(id, label)| serde_json::json!({"identifier": id, "label": label, "role": "button"}));
    serde_json::from_value(serde_json::json!({
        "hardwareKeyboard": "connected", "device": "simulator", "udid": UDID,
        "focused": focused, "focusRead": focus_read,
    }))
    .expect("a keyboard state")
}

fn around(before: KeyboardState, after: KeyboardState) -> Option<Result<(), String>> {
    KeyPressed {
        sent_as: SentAs::HardwareKey,
        before: Some(before),
        after: AfterKey::Read(after),
        hardware_keyboard_set: true,
    }
    .focus_moved()
}

#[test]
fn focus_moved_only_when_another_element_has_it() {
    let on = |id, label| read_state(Some((id, label)), true);
    let nothing = || read_state(None, true);
    assert_eq!(around(on("a", "one"), on("b", "two")), Some(Ok(())));
    assert_eq!(around(nothing(), on("a", "one")), Some(Ok(())));
    assert_eq!(around(on("a", "one"), nothing()), Some(Ok(())));
    // one identifier whose label changed is one element
    assert_eq!(
        around(on("a", "one"), on("a", "one, selected")),
        Some(Err(
            "the focused element is the same before and after the key (the button \"a\") after looking for 3 s; what \
             else the key did is the app's state"
                .to_string()
        ))
    );
    // without identifiers the label and the role tell two elements apart
    assert_eq!(around(on("", "one"), on("", "two")), Some(Ok(())));
    assert_eq!(around(on("", "one"), on("a", "one")), Some(Ok(())));
    assert!(matches!(around(on("", "one"), on("", "one")), Some(Err(_))));
    assert_eq!(
        around(nothing(), nothing()),
        Some(Err(
            "the focused element is the same before and after the key (nothing is focused) after looking for 3 s; \
             what else the key did is the app's state"
                .to_string()
        ))
    );
}

#[test]
fn focus_that_was_not_read_is_not_focus_that_stayed_or_moved() {
    let unread = |when: &str| {
        Some(Err(format!(
            "the focused element could not be read {when} the key (the read was skipped, the \
             app was not in front, or its elements could not be read), so whether the key moved \
             the focus is not known"
        )))
    };
    let on = |id| read_state(Some((id, "one")), true);
    let not_read = || read_state(None, false);
    assert_eq!(around(not_read(), on("a")), unread("before"));
    assert_eq!(around(on("a"), not_read()), unread("after"));
    assert_eq!(around(not_read(), not_read()), unread("before"));
    let no_state = KeyPressed {
        sent_as: SentAs::DeviceButton,
        before: None,
        after: AfterKey::NotAsked,
        hardware_keyboard_set: true,
    };
    assert_eq!(no_state.focus_moved(), None);
}

//! What a key asks, read around it: tab, return and shift+tab ask that the
//! focus moves, and the focused element is read until another element has
//! it or the bound has passed; any other key or combination is answered at
//! once, with nothing read after it. Where the runner reports no keyboard
//! state, only a device button keeps its sentence. back is refused: what
//! the runner saw after it has no place in a key's answer. Two focused
//! elements are one by identifier where both have one.

use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, KeyAsks, KeyPressed};
use smix_input::KeyName;
use smix_runner_client::KeyboardState;

use super::a_key_goes_where_the_keyboard_state_says::{
    Pressed, UDID, device, device_unset, key, no_keys, state,
};
use crate::plain_runner::Answer;

#[tokio::test]
async fn an_arrow_key_is_answered_at_once_with_nothing_read_after_it() {
    let (driver, asked, host) = device(
        &[state("connected", "simulator", Some("hk_one"))],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::ArrowDown), "down")
        .await
        .expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "arrowDown".to_string())]);
    assert_eq!(
        pressed.asks,
        KeyAsks::Nothing(
            "an arrow key has no read-back: it may move a caret, a selection or nothing"
        )
    );
    assert_eq!((pressed.after, pressed.looked), (AfterKey::NotAsked, None));
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn tab_is_read_until_the_focus_moved_and_says_how_long_it_looked() {
    let one = || state("connected", "simulator", Some("hk_one"));
    let (driver, asked, _host) = device(
        &[
            one(),
            one(),
            state("connected", "simulator", Some("hk_two")),
        ],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect("pressed");
    assert_eq!(pressed.focus_moved(), Some(Ok(())));
    assert!(pressed.looked.is_some(), "{pressed:?}");
    assert_eq!(asked.methods(), ["GET /keyboard-state"; 3]);
}

#[tokio::test]
async fn shift_tab_is_read_until_the_focus_moved_as_tab_is() {
    let one = || state("connected", "simulator", Some("hk_one"));
    let (driver, asked, host) = device(
        &[
            one(),
            one(),
            state("connected", "simulator", Some("hk_two")),
        ],
        Pressed::default(),
    );
    let combo = KeyAsked::Combo("shift+tab".parse().expect("a combination"));
    let pressed = driver
        .press_key_saying(&combo, "shift+tab")
        .await
        .expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "shift+tab".to_string())]);
    assert_eq!(pressed.asks, KeyAsks::FocusMoves);
    assert_eq!(pressed.focus_moved(), Some(Ok(())));
    assert!(pressed.looked.is_some(), "{pressed:?}");
    // one read before the key and two after it
    assert_eq!(asked.methods(), ["GET /keyboard-state"; 3]);
}

#[tokio::test]
async fn another_combination_is_answered_at_once_with_nothing_read_after_it() {
    let (driver, asked, host) = device(
        &[state("connected", "simulator", Some("hk_one"))],
        Pressed::default(),
    );
    let combo = KeyAsked::Combo("cmd+a".parse().expect("a combination"));
    let pressed = driver
        .press_key_saying(&combo, "cmd+a")
        .await
        .expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "meta+a".to_string())]);
    assert_eq!(
        pressed.focus_moved(),
        Some(Err(
            "a key pressed with modifiers held has no read-back: it may run a key \
             command of the app, move the focus or nothing"
                .to_string()
        ))
    );
    assert_eq!((pressed.after, pressed.looked), (AfterKey::NotAsked, None));
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn back_is_refused_and_nothing_is_sent() {
    let (driver, asked, host) = device(
        &[state("connected", "simulator", Some("hk_one"))],
        Pressed::default(),
    );
    let failure = driver
        .press_key_saying(&key(KeyName::Back), "back")
        .await
        .expect_err("refused");
    assert_eq!(failure.cause, smix_error::Cause::Flow);
    assert_eq!(
        failure.message,
        "pressing back: back is pressed with back_saying or press_key_read, which read what \
         the runner saw of the screen after it; a key's answer has no place for that, so back \
         is not pressed here"
    );
    assert_eq!(asked.methods(), Vec::<String>::new());
    assert_eq!(host.keys(), no_keys());
}

#[tokio::test]
async fn an_arrow_where_the_runner_reports_no_keyboard_state_has_the_general_reason() {
    let (driver, _asked, _host) = device(&[Answer::new("404 Not Found", "")], Pressed::default());
    let pressed = driver
        .press_key_saying(&key(KeyName::ArrowDown), "down")
        .await
        .expect("an Apple TV's remote");
    assert_eq!(pressed.before, None);
    assert_eq!(pressed.focus_moved(), None);
}

#[tokio::test]
async fn without_a_keyboard_return_is_the_software_keyboard_s_key() {
    let (driver, asked, host) = device_unset(
        &[
            state("not-connected", "simulator", Some("field")),
            // the focus leaves the field, so return's read ends at the first look
            state("not-connected", "simulator", None),
        ],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Return), "return")
        .await
        .expect("pressed");
    assert_eq!(pressed.sent_as, SentAs::SoftwareKeyboard);
    assert_eq!(host.keys(), no_keys());
    assert_eq!(
        asked.methods(),
        [
            "GET /keyboard-state",
            "POST /press-key",
            "GET /keyboard-state"
        ]
    );
    let requests = asked.lock().expect("log");
    assert_eq!(requests[1].1["key"], "return");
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
        asks: KeyAsks::FocusMoves,
        looked: None,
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
            "the focused element is the same before and after the key (the button \"a\"), after looking until the 3 s bound; what \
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
            "the focused element is the same before and after the key (nothing is focused), after looking until the 3 s bound; \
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
        asks: KeyAsks::FocusMoves,
        looked: None,
    };
    assert_eq!(no_state.focus_moved(), None);
}

/// An arrow asks nothing that can be read back, so a keyboard state read
/// before it does not turn it into a key that moved the focus.
#[test]
fn an_arrow_read_around_is_not_said_to_have_moved_the_focus() {
    let mut checked = 0;
    for arrow in [
        KeyName::ArrowUp,
        KeyName::ArrowDown,
        KeyName::ArrowLeft,
        KeyName::ArrowRight,
    ] {
        let mut pressed = KeyPressed {
            sent_as: SentAs::HardwareKey,
            before: Some(read_state(Some(("a", "one")), true)),
            after: AfterKey::NotAsked,
            hardware_keyboard_set: true,
            asks: KeyAsks::of(&KeyAsked::Key(arrow)),
            looked: None,
        };
        let why = "an arrow key has no read-back: it may move a caret, a selection or nothing";
        assert_eq!(pressed.focus_moved(), Some(Err(why.to_string())), "{arrow}");
        pressed.before = None;
        assert_eq!(pressed.focus_moved(), None, "{arrow}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

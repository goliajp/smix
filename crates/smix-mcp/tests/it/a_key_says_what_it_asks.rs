//! `smix_press_key` answers each key by what it asks that can be read
//! back: tab, return and shift+tab by whether the focus moved, with how
//! long it was looked for; every other key at once, unverified, with why
//! for its kind of key and no `lookedMs`. Where the runner reports no
//! keyboard state, only a device button and back keep their sentence.

use std::time::Duration;

use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, KeyAsks, KeyPressed};
use smix_input::KeyName;
use smix_mcp::read_back::{PRESS_KEY, ReadBack};

/// A keyboard state as the runner's `/keyboard-state` answers it, with
/// `focused` focused.
fn state<T: serde::de::DeserializeOwned>(focused: &str) -> T {
    serde_json::from_value(serde_json::json!({
        "hardwareKeyboard": "connected", "device": "simulator", "udid": "U",
        "focused": {"identifier": focused, "label": focused, "role": "button"},
        "focusRead": true,
    }))
    .expect("a keyboard state")
}

/// A key pressed and read as the driver reads it: the focus moved where
/// the key asks that, and nothing was read after any other key.
fn pressed(key: KeyName) -> KeyPressed {
    pressed_asked(&KeyAsked::Key(key))
}

fn pressed_asked(asked: &KeyAsked) -> KeyPressed {
    let asks = KeyAsks::of(asked);
    let (after, looked) = match asks {
        KeyAsks::FocusMoves => (
            AfterKey::Read(state("two")),
            Some(Duration::from_millis(250)),
        ),
        KeyAsks::Nothing(_) => (AfterKey::NotAsked, None),
    };
    KeyPressed {
        sent_as: SentAs::HardwareKey,
        before: Some(state("one")),
        after,
        asks,
        looked,
        hardware_keyboard_set: true,
    }
}

#[test]
fn every_key_is_answered_by_what_it_asks() {
    let (mut at_once, mut focus) = (0, 0);
    for key in KeyName::ALL {
        let pressed = pressed(key);
        let fields = ReadBack::of_key(Some(&pressed))
            .looked(pressed.looked)
            .fields();
        match pressed.asks {
            KeyAsks::FocusMoves => {
                assert_eq!(fields["verified"], true, "{key}: {fields}");
                assert_eq!(fields["lookedMs"], 250, "{key}: {fields}");
                focus += 1;
            }
            KeyAsks::Nothing(why) => {
                assert_eq!(fields["verified"], false, "{key}: {fields}");
                assert_eq!(fields["why"], why, "{key}: {fields}");
                assert!(fields.get("lookedMs").is_none(), "{key}: {fields}");
                at_once += 1;
            }
        }
    }
    // shift+tab is a combination, not a named key: counted on its own
    let shift_tab = pressed_asked(&KeyAsked::Combo(
        "shift+tab".parse().expect("a combination"),
    ));
    let fields = ReadBack::of_key(Some(&shift_tab))
        .looked(shift_tab.looked)
        .fields();
    assert_eq!(fields["verified"], true, "shift+tab: {fields}");
    assert_eq!(fields["lookedMs"], 250, "shift+tab: {fields}");
    focus += 1;
    assert_eq!((at_once, focus), (12, 3));
    assert_eq!(at_once + focus, KeyName::ALL.len() + 1);
    let arrow = pressed(KeyName::ArrowLeft);
    assert_eq!(
        ReadBack::of_key(Some(&arrow)).why(),
        Some("an arrow key has no read-back: it may move a caret, a selection or nothing")
    );
}

/// A key where the runner reports no keyboard state (an Apple TV): no
/// state before it, nothing after it.
fn unread(key: KeyName) -> KeyPressed {
    KeyPressed {
        sent_as: SentAs::RunnerKey,
        before: None,
        after: AfterKey::NotAsked,
        asks: KeyAsks::of(&KeyAsked::Key(key)),
        looked: None,
        hardware_keyboard_set: false,
    }
}

#[test]
fn where_no_keyboard_state_is_read_only_back_and_a_device_button_keep_their_sentence() {
    let why = |key| {
        ReadBack::of_key(Some(&unread(key)))
            .why()
            .map(str::to_owned)
    };
    assert_eq!(
        why(KeyName::Back).as_deref(),
        Some(
            "back pressed as a key has no read-back: what the runner saw of the screen after \
             it is not read on this path"
        )
    );
    assert_eq!(
        why(KeyName::Home).as_deref(),
        Some(
            "a device button has no read-back: it acts on the device and not on the focused element"
        )
    );
    assert_eq!(
        why(KeyName::ArrowDown),
        ReadBack::unread(PRESS_KEY).why().map(str::to_owned)
    );
    assert_eq!(
        why(KeyName::Tab),
        ReadBack::unread(PRESS_KEY).why().map(str::to_owned)
    );
}

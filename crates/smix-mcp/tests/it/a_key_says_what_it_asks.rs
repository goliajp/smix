//! `smix_press_key` answers each key by what it asks that can be read
//! back: tab and return by whether the focus moved, with how long it was
//! looked for; every other key at once, unverified, with why for its kind
//! of key and no `lookedMs`.

use std::time::Duration;

use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, KeyAsks, KeyPressed};
use smix_input::KeyName;
use smix_mcp::read_back::ReadBack;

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
    let asks = KeyAsks::of(&KeyAsked::Key(key));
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
    assert_eq!((at_once, focus), (12, 2));
    assert_eq!(at_once + focus, KeyName::ALL.len());
    let arrow = pressed(KeyName::ArrowLeft);
    assert_eq!(
        ReadBack::of_key(Some(&arrow)).why(),
        Some("an arrow key has no read-back: it may move a caret, a selection or nothing")
    );
}

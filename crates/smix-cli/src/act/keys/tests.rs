use super::*;
use smix_driver::AfterKey;
use smix_driver::KeyAsks;
use smix_driver::key_route::SentAs;
use smix_input::KeyName;
use smix_runner_client::{HardwareKeyboard, KeyboardDevice, KeyboardState};

fn element(identifier: &str) -> FocusedElement {
    FocusedElement {
        identifier: identifier.into(),
        label: "two".into(),
        role: "button".into(),
    }
}

fn state(focused: Option<&str>) -> KeyboardState {
    KeyboardState {
        hardware_keyboard: HardwareKeyboard::Connected,
        device: KeyboardDevice::Simulator,
        udid: Some("U".into()),
        focused: focused.map(element),
        focus_read: true,
    }
}

fn said(outcome: &Outcome) -> serde_json::Value {
    serde_json::to_value(outcome).expect("a result serializes")
}

#[test]
fn a_key_is_a_name_or_a_combination() {
    assert_eq!(asked("Enter").unwrap(), KeyAsked::Key(KeyName::Return));
    assert_eq!(
        asked("volume-up").unwrap(),
        KeyAsked::Key(KeyName::VolumeUp)
    );
    assert_eq!(
        asked("Shift+Tab").unwrap(),
        KeyAsked::Combo("shift+tab".parse().unwrap())
    );
    assert_eq!(
        asked("cmd+a").unwrap(),
        KeyAsked::Combo("meta+a".parse().unwrap())
    );
    let e = asked("shift+banana").unwrap_err().to_string();
    assert!(
        e.starts_with(
            "invalid selector `key:shift+banana`: \"banana\" in \"shift+banana\" is not a key"
        ),
        "{e}"
    );
    let e = asked("banana").unwrap_err().to_string();
    assert!(e.contains("unknown key \"banana\""), "{e}");
}

#[test]
fn a_key_that_moved_focus_is_verified_and_both_elements_are_carried() {
    let pressed = KeyPressed {
        sent_as: SentAs::HardwareKey,
        before: Some(state(Some("hk_one"))),
        after: AfterKey::Read(state(Some("hk_two"))),
        hardware_keyboard_set: true,
        asks: KeyAsks::FocusMoves,
        looked: None,
    };
    assert_eq!(
        said(&pressed_on_ios(None, &pressed)),
        serde_json::json!({
            "ok": true,
            "device": null,
            "verb": "press-key",
            "before": { "focused": { "identifier": "hk_one", "label": "two", "role": "button" } },
            "after": {
                "focused": { "identifier": "hk_two", "label": "two", "role": "button" },
                "hardwareKeyboard": "connected",
                "hardwareKeyboardSet": true,
                "sentAs": "hardware key",
            },
            "verified": true,
            "why": null,
            "readOutcome": "matched",
            // the focus is read once on an iPhone, which the command names without a device
            "readOnce": true,
        })
    );
}

#[test]
fn a_key_that_left_focus_where_it_was_is_not_verified_and_names_the_element() {
    let pressed = |focused: Option<&str>| KeyPressed {
        sent_as: SentAs::SoftwareKeyboard,
        before: Some(state(focused)),
        after: AfterKey::Read(state(focused)),
        hardware_keyboard_set: false,
        asks: KeyAsks::FocusMoves,
        looked: None,
    };
    let got = said(&pressed_on_ios(None, &pressed(Some("hk_two"))));
    assert_eq!(got["verified"], false);
    assert_eq!(
        got["why"],
        "the focused element is the same before and after the key (the button \"hk_two\"), \
         after looking until the 3 s bound; \
         what else the key did is the app's state"
    );
    assert_eq!(got["after"]["sentAs"], "software keyboard");
    // what the device reports and what was set through smix are told apart
    assert_eq!(got["after"]["hardwareKeyboard"], "connected");
    assert_eq!(got["after"]["hardwareKeyboardSet"], false);
    let got = said(&pressed_on_ios(None, &pressed(None)));
    assert_eq!(
        got["why"],
        "the focused element is the same before and after the key (nothing is focused), \
         after looking until the 3 s bound; \
         what else the key did is the app's state"
    );
    assert!(got["before"]["focused"].is_null());
    assert!(got["after"]["focused"].is_null());
}

#[test]
fn focus_gained_or_lost_is_a_move() {
    let verified = |before: Option<&str>, after: Option<&str>| {
        let pressed = KeyPressed {
            sent_as: SentAs::HardwareKey,
            before: Some(state(before)),
            after: AfterKey::Read(state(after)),
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        said(&pressed_on_ios(None, &pressed))["verified"].clone()
    };
    assert_eq!(verified(None, Some("a")), true);
    assert_eq!(verified(Some("a"), None), true);
    assert_eq!(verified(Some("a"), Some("b")), true);
    assert_eq!(verified(Some("a"), Some("a")), false);
}

#[test]
fn focus_that_could_not_be_read_is_not_verified_and_says_which_read() {
    let unread = KeyboardState {
        focus_read: false,
        ..state(None)
    };
    let mut said_so = 0;
    for (before, after, when) in [
        (unread.clone(), state(Some("hk_two")), "before"),
        (state(Some("hk_one")), unread.clone(), "after"),
    ] {
        let pressed = KeyPressed {
            sent_as: SentAs::HardwareKey,
            before: Some(before),
            after: AfterKey::Read(after),
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        let got = said(&pressed_on_ios(None, &pressed));
        assert_eq!(got["verified"], false, "{when}");
        let why = got["why"].as_str().expect("a reason");
        assert!(
            why.starts_with(&format!(
                "the focused element could not be read {when} the key"
            )),
            "{why}"
        );
        assert_eq!(got["after"]["sentAs"], "hardware key");
        said_so += 1;
    }
    assert_eq!(said_so, 2);
}

#[test]
fn a_key_whose_read_afterwards_failed_is_printed_as_sent_and_not_verified() {
    let pressed = KeyPressed {
        sent_as: SentAs::HardwareKey,
        before: Some(state(Some("hk_one"))),
        after: AfterKey::Unread("runner /keyboard-state answered 500".into()),
        hardware_keyboard_set: true,
        asks: KeyAsks::FocusMoves,
        looked: None,
    };
    let got = said(&pressed_on_ios(None, &pressed));
    assert_eq!(got["ok"], true);
    assert_eq!(got["verified"], false);
    assert_eq!(
        got["why"],
        "the key was sent, and the keyboard state could not be read after it: runner \
         /keyboard-state answered 500"
    );
    assert_eq!(got["before"]["focused"]["identifier"], "hk_one");
    assert_eq!(
        got["after"],
        serde_json::json!({ "sentAs": "hardware key" })
    );
}

#[test]
fn a_key_with_no_keyboard_state_read_gives_the_table_s_reason_and_how_it_was_sent() {
    let mut checked = 0;
    for sent_as in [SentAs::DeviceButton, SentAs::RunnerKey] {
        let pressed = KeyPressed {
            sent_as,
            before: None,
            after: AfterKey::NotAsked,
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        let got = said(&pressed_on_ios(None, &pressed));
        assert_eq!(got["verified"], false);
        assert_eq!(got["why"], changes::PRESS_KEY.why());
        assert!(got["before"].is_null());
        assert_eq!(
            got["after"],
            serde_json::json!({ "sentAs": sent_as.as_str() })
        );
        checked += 1;
    }
    assert_eq!(checked, 2);
}

/// Every way a key is sent, with every keyboard state read before and
/// after it, on every device a result names.
#[test]
fn every_key_sent_ends_in_a_result_whatever_was_read_around_it() {
    use crate::outcome::held::{devices, held};
    let states = || {
        let mut states = Vec::new();
        for hardware_keyboard in [HardwareKeyboard::Connected, HardwareKeyboard::NotConnected] {
            // a value added to either enum stops this compiling
            match hardware_keyboard {
                HardwareKeyboard::Connected | HardwareKeyboard::NotConnected => {}
            }
            for device in [KeyboardDevice::Simulator, KeyboardDevice::Physical] {
                match device {
                    KeyboardDevice::Simulator | KeyboardDevice::Physical => {}
                }
                for (focused, focus_read) in [
                    (Some("a"), true),
                    (Some("b"), true),
                    (None, true),
                    (None, false),
                ] {
                    states.push(KeyboardState {
                        hardware_keyboard,
                        device,
                        udid: None,
                        focused: focused.map(element),
                        focus_read,
                    });
                }
            }
        }
        states
    };
    let befores = || std::iter::once(None).chain(states().into_iter().map(Some));
    let afters = || {
        let mut afters = vec![AfterKey::NotAsked, AfterKey::Unread("EIO".into())];
        afters.extend(states().into_iter().map(AfterKey::Read));
        for after in &afters {
            // a reading added to the enum stops this compiling
            match after {
                AfterKey::NotAsked | AfterKey::Unread(_) | AfterKey::Read(_) => {}
            }
        }
        afters
    };
    let (mut built, mut as_asked) = (0, 0);
    for device in devices() {
        for sent_as in SentAs::ALL {
            for before in befores() {
                for after in afters() {
                    for hardware_keyboard_set in [true, false] {
                        let pressed = KeyPressed {
                            sent_as,
                            before: before.clone(),
                            after: after.clone(),
                            hardware_keyboard_set,
                            asks: KeyAsks::FocusMoves,
                            looked: None,
                        };
                        let yes = pressed.focus_moved() == Some(Ok(()));
                        let at = format!("{device:?} {pressed:?}");
                        let device = device.clone();
                        held("press-key", yes, &at, || {
                            pressed_on_ios(Some(device), &pressed)
                        });
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
    }
    assert_eq!(states().len(), 16);
    assert_eq!(built, 4 * 4 * 17 * 18 * 2);
    assert!(as_asked > 0, "no walk read a focus that moved");
}

mod arrow;

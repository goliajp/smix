use super::*;
use crate::outcome::result::Outcome;
use crate::outcome::{Device, fields};
use smix_driver::KeyPressed;
use smix_driver::key_route::KeyAsked;
use smix_runner_client::FocusedElement;

/// The key the command line names: a key as a flow's `pressKey` names it
/// ([`KeyName::from_name`]), or with a `+` a combination (`shift+tab`).
fn asked(key_str: &str) -> Result<KeyAsked, ActError> {
    key_str
        .parse::<KeyAsked>()
        .map_err(|e| ActError::BadSelector(format!("key:{key_str}"), e))
}

/// `smix press-key <key>` — press a key, or a key with modifiers held.
pub async fn cmd_press_key(key_str: String, port: u16, platform: Platform) -> Result<(), ActError> {
    let key = asked(&key_str)?;
    let failed = ActError::line;
    if key == KeyAsked::Key(KeyName::Back) {
        // the trait's back drops which of its readings the runner settled by
        let settled_by = match platform {
            Platform::Ios => {
                let d = SimctlDriver::new(runner_client(port));
                d.back_saying().await
            }
            Platform::Android => {
                let d = AndroidDriver::new(runner_client(port));
                d.back_saying().await
            }
        };
        let verified = back_seen(settled_by.map_err(failed)?.as_deref());
        println!("pressed key:{key_str}");
        changes::PRESS_KEY.read(acted_on(), verified).print();
        return Ok(());
    }
    match platform {
        Platform::Android => {
            let driver = driver_for(platform, port);
            match key {
                KeyAsked::Key(name) => driver.press_key(name).await,
                KeyAsked::Combo(combo) => driver.press_key_combo(&combo).await,
            }
            .map_err(failed)?;
            println!("pressed key:{key_str}");
            changes::PRESS_KEY.unread(acted_on()).print();
        }
        Platform::Ios => {
            let pressed = SimctlDriver::new(runner_client(port))
                .press_key_saying(&key, key_str.trim())
                .await
                .map_err(failed)?;
            println!("pressed key:{key_str}");
            println!("  sent as: {}", pressed.sent_as.as_str());
            if let (Some(before), Some(after)) = (&pressed.before, pressed.after_state()) {
                println!(
                    "  focused: {} -> {}",
                    named(before.focused.as_ref()),
                    named(after.focused.as_ref())
                );
            }
            pressed_on_ios(acted_on(), &pressed).print();
        }
    }
    Ok(())
}

fn named(focused: Option<&FocusedElement>) -> String {
    focused.map_or_else(|| "nothing".into(), FocusedElement::to_string)
}

/// What a key press on an iPhone or iPad says: how the key was sent, and
/// where the keyboard state was read, what had focus before and after.
fn pressed_on_ios(device: Option<Device>, pressed: &KeyPressed) -> Outcome {
    let sent_as = pressed.sent_as.as_str();
    let (Some(before), Some(moved)) = (&pressed.before, pressed.focus_moved()) else {
        // a device button, or a device whose runner reports no keyboard state
        return changes::PRESS_KEY
            .unread(device)
            .after(&fields!({ "sentAs": sent_as }));
    };
    let verified = match moved {
        Ok(()) => Verified::read_as_asked(&pressed.after),
        Err(stayed) => Verified::No(stayed),
    };
    let read = changes::PRESS_KEY
        .read(device, verified)
        .before(&fields!({ "focused": before.focused }));
    match pressed.after_state() {
        Some(after) => read.after(&fields!({
            "focused": after.focused,
            "hardwareKeyboard": after.hardware_keyboard,
            "hardwareKeyboardSet": pressed.hardware_keyboard_set,
            "sentAs": sent_as,
        })),
        // the key was sent and nothing was read after it
        None => read.after(&fields!({ "sentAs": sent_as })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_driver::AfterKey;
    use smix_driver::key_route::SentAs;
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
        };
        let got = said(&pressed_on_ios(None, &pressed(Some("hk_two"))));
        assert_eq!(got["verified"], false);
        assert_eq!(
            got["why"],
            "the focused element is the same before and after the key (the button \"hk_two\"); \
             what else the key did is the app's state"
        );
        assert_eq!(got["after"]["sentAs"], "software keyboard");
        // what the device reports and what was set through smix are told apart
        assert_eq!(got["after"]["hardwareKeyboard"], "connected");
        assert_eq!(got["after"]["hardwareKeyboardSet"], false);
        let got = said(&pressed_on_ios(None, &pressed(None)));
        assert_eq!(
            got["why"],
            "the focused element is the same before and after the key (nothing is focused); \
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
                for device in [KeyboardDevice::Simulator, KeyboardDevice::Physical] {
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
}

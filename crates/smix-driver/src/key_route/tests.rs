use super::*;
use smix_input::ComboKey;

const UDID: &str = "0A000000-0000-4000-8000-0000000005C1";

/// The keys the software keyboard has.
const SOFT: [KeyName; 3] = [KeyName::Return, KeyName::Space, KeyName::Delete];
/// The keys only a hardware keyboard has.
const HARD_ONLY: [KeyName; 6] = [
    KeyName::Tab,
    KeyName::Escape,
    KeyName::ArrowUp,
    KeyName::ArrowDown,
    KeyName::ArrowLeft,
    KeyName::ArrowRight,
];
const BUTTONS: [KeyName; 5] = [
    KeyName::Home,
    KeyName::Lock,
    KeyName::VolumeUp,
    KeyName::VolumeDown,
    KeyName::Back,
];

fn state(device: KeyboardDevice, keyboard: HardwareKeyboard) -> KeyboardState {
    KeyboardState {
        hardware_keyboard: keyboard,
        device,
        udid: match device {
            KeyboardDevice::Simulator => Some(UDID.to_string()),
            KeyboardDevice::Physical => None,
        },
        focused: None,
        focus_read: true,
    }
}

fn every_state() -> [Option<KeyboardState>; 5] {
    use HardwareKeyboard::{Connected, NotConnected};
    use KeyboardDevice::{Physical, Simulator};
    [
        None,
        Some(state(Simulator, Connected)),
        Some(state(Simulator, NotConnected)),
        Some(state(Physical, Connected)),
        Some(state(Physical, NotConnected)),
    ]
}

/// What the ruling says for a keyboard key in `state`.
fn ruled(state: Option<&KeyboardState>, key: KeyName, soft: bool) -> KeyRoute {
    let Some(state) = state else {
        return KeyRoute::Runner(key, SentAs::RunnerKey);
    };
    let without = match (state.device, state.hardware_keyboard) {
        (KeyboardDevice::Simulator, HardwareKeyboard::Connected) => {
            return KeyRoute::Hardware(Chord::of_key(key).expect("a keyboard key"));
        }
        (KeyboardDevice::Simulator, HardwareKeyboard::NotConnected) => NotPressed::NotConnected,
        (KeyboardDevice::Physical, _) => NotPressed::Physical,
    };
    if soft {
        KeyRoute::Runner(key, SentAs::SoftwareKeyboard)
    } else {
        KeyRoute::Refused(without)
    }
}

#[test]
fn the_three_kinds_of_key_are_every_key() {
    let mut all: Vec<KeyName> = SOFT.into_iter().chain(HARD_ONLY).chain(BUTTONS).collect();
    assert_eq!(all.len(), KeyName::ALL.len());
    all.sort_by_key(|k| KeyName::ALL.iter().position(|a| a == k));
    assert_eq!(all, KeyName::ALL);
}

#[test]
fn every_key_in_every_state_goes_where_the_ruling_says() {
    let mut checked = 0;
    for state in every_state() {
        let state = state.as_ref();
        for key in SOFT {
            assert_eq!(
                route(state, &KeyAsked::Key(key)),
                ruled(state, key, true),
                "{key} in {state:?}"
            );
            checked += 1;
        }
        for key in HARD_ONLY {
            assert_eq!(
                route(state, &KeyAsked::Key(key)),
                ruled(state, key, false),
                "{key} in {state:?}"
            );
            checked += 1;
        }
        for key in BUTTONS {
            assert_eq!(
                route(state, &KeyAsked::Key(key)),
                KeyRoute::Runner(key, SentAs::DeviceButton),
                "{key} in {state:?}"
            );
            assert!(is_device_button(&KeyAsked::Key(key)));
            checked += 1;
        }
    }
    assert_eq!(checked, 70);
}

#[test]
fn the_ruling_written_out_for_tab_and_return() {
    use HardwareKeyboard::{Connected, NotConnected};
    use KeyboardDevice::{Physical, Simulator};
    let tab = KeyAsked::Key(KeyName::Tab);
    let ret = KeyAsked::Key(KeyName::Return);
    let chord = |k| KeyRoute::Hardware(Chord::of_key(k).unwrap());
    assert_eq!(
        route(Some(&state(Simulator, Connected)), &tab),
        chord(KeyName::Tab)
    );
    assert_eq!(
        route(Some(&state(Simulator, Connected)), &ret),
        chord(KeyName::Return)
    );
    assert_eq!(
        route(Some(&state(Simulator, NotConnected)), &tab),
        KeyRoute::Refused(NotPressed::NotConnected)
    );
    assert_eq!(
        route(Some(&state(Simulator, NotConnected)), &ret),
        KeyRoute::Runner(KeyName::Return, SentAs::SoftwareKeyboard)
    );
    assert_eq!(
        route(Some(&state(Physical, Connected)), &tab),
        KeyRoute::Refused(NotPressed::Physical)
    );
    assert_eq!(
        route(Some(&state(Physical, Connected)), &ret),
        KeyRoute::Runner(KeyName::Return, SentAs::SoftwareKeyboard)
    );
    assert_eq!(
        route(None, &tab),
        KeyRoute::Runner(KeyName::Tab, SentAs::RunnerKey)
    );
    assert!(!is_device_button(&tab) && !is_device_button(&ret));
}

#[test]
fn a_combination_is_a_hardware_key_or_is_refused() {
    use HardwareKeyboard::{Connected, NotConnected};
    use KeyboardDevice::{Physical, Simulator};
    let mut checked = 0;
    for spelled in ["shift+tab", "cmd+a", "ctrl+alt+delete", "alt+f4", "ctrl+7"] {
        let combo: KeyCombo = spelled.parse().unwrap();
        let asked = KeyAsked::Combo(combo);
        assert!(!is_device_button(&asked));
        assert_eq!(
            route(None, &asked),
            KeyRoute::Refused(NotPressed::NoKeyboardState)
        );
        assert_eq!(
            route(Some(&state(Simulator, Connected)), &asked),
            KeyRoute::Hardware(Chord::try_from(&combo).unwrap())
        );
        assert_eq!(
            route(Some(&state(Simulator, NotConnected)), &asked),
            KeyRoute::Refused(NotPressed::NotConnected)
        );
        for keyboard in [Connected, NotConnected] {
            assert_eq!(
                route(Some(&state(Physical, keyboard)), &asked),
                KeyRoute::Refused(NotPressed::Physical)
            );
        }
        checked += 5;
    }
    assert_eq!(checked, 25);
}

#[test]
fn a_combination_naming_no_keyboard_key_is_refused_by_name() {
    let asked = KeyAsked::Combo(KeyCombo {
        ctrl: true,
        shift: false,
        alt: false,
        meta: false,
        key: ComboKey::Char('é'),
    });
    let connected = state(KeyboardDevice::Simulator, HardwareKeyboard::Connected);
    let KeyRoute::Refused(why) = route(Some(&connected), &asked) else {
        panic!("é is on no keyboard smix presses");
    };
    assert_eq!(
        refusal(&asked, "ctrl+é", &why, Some(UDID)),
        "pressing ctrl+é: é in ctrl+é is not a key on a keyboard."
    );
}

#[test]
fn a_refusal_names_the_key_the_reason_and_the_setting() {
    let tab = KeyAsked::Key(KeyName::Tab);
    assert_eq!(
        refusal(&tab, "tab", &NotPressed::NotConnected, Some(UDID)),
        format!(
            "pressing tab: this simulator has no hardware keyboard connected, and the software \
             keyboard has no tab key. Connect one with `smix sim settings --device {UDID} \
             hardware-keyboard=on` and press tab again."
        )
    );
    let combo = KeyAsked::Combo("shift+tab".parse().unwrap());
    assert_eq!(
        refusal(&combo, "shift+tab", &NotPressed::NotConnected, Some(UDID)),
        format!(
            "pressing shift+tab: this simulator has no hardware keyboard connected, and the \
             software keyboard presses no key combination. Connect one with `smix sim settings \
             --device {UDID} hardware-keyboard=on` and press shift+tab again."
        )
    );
    let physical = refusal(&tab, "tab", &NotPressed::Physical, None);
    assert!(
        physical.starts_with("pressing tab: this is a physical iPhone or iPad,"),
        "{physical}"
    );
    assert!(physical.contains("is not measured"), "{physical}");
    assert!(
        physical.contains("`smix sim settings --device <udid> hardware-keyboard=on`"),
        "{physical}"
    );
    let none = refusal(&combo, "shift+tab", &NotPressed::NoKeyboardState, None);
    assert!(none.starts_with("pressing shift+tab: "), "{none}");
    assert!(none.contains("reports no keyboard state"), "{none}");
    assert!(none.contains("hardware-keyboard=on"), "{none}");
}

#[test]
fn a_key_is_asked_for_by_name_or_as_a_combination() {
    assert_eq!("tab".parse(), Ok(KeyAsked::Key(KeyName::Tab)));
    assert_eq!("Volume Up".parse(), Ok(KeyAsked::Key(KeyName::VolumeUp)));
    assert_eq!(
        "Shift+Tab".parse(),
        Ok(KeyAsked::Combo("shift+tab".parse().unwrap()))
    );
    assert_eq!(
        "shift+tab".parse::<KeyAsked>().unwrap().to_string(),
        "shift+tab"
    );
    assert_eq!("up".parse::<KeyAsked>().unwrap().to_string(), "arrowUp");
    let unknown = "banana".parse::<KeyAsked>().unwrap_err();
    assert!(unknown.starts_with("unknown key \"banana\""), "{unknown}");
    let bad = "hyper+a".parse::<KeyAsked>().unwrap_err();
    assert!(bad.contains("not a modifier"), "{bad}");
}

#[test]
fn every_way_a_key_is_sent_has_its_own_words() {
    let words: std::collections::BTreeSet<&str> = SentAs::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(words.len(), 4);
    assert_eq!(SentAs::HardwareKey.as_str(), "hardware key");
    assert_eq!(SentAs::SoftwareKeyboard.as_str(), "software keyboard");
    assert_eq!(SentAs::DeviceButton.as_str(), "device button");
}

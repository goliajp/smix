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

/// What the ruling says for a keyboard key in `state`, on a device whose
/// keyboard was (`set`) or was not set on through smix.
fn ruled(state: Option<&KeyboardState>, set: bool, key: KeyName, soft: bool) -> KeyRoute {
    use HardwareKeyboard::{Connected, NotConnected};
    use KeyboardDevice::{Physical, Simulator};
    let Some(state) = state else {
        return KeyRoute::Runner(key, SentAs::RunnerKey);
    };
    let without = match (state.device, set, state.hardware_keyboard) {
        (Simulator, true, Connected) => {
            return KeyRoute::Hardware(Chord::of_key(key).expect("a keyboard key"));
        }
        (Simulator, true, NotConnected) => {
            return KeyRoute::Refused(NotPressed::SetNotConnected);
        }
        (Simulator, false, NotConnected) => NotPressed::NotConnected,
        (Simulator, false, Connected) => NotPressed::ConnectedNotSet,
        (Physical, _, _) => NotPressed::Physical,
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
    let mut hardware = 0;
    for (set, state) in [false, true]
        .into_iter()
        .flat_map(|set| every_state().map(|state| (set, state)))
    {
        let state = state.as_ref();
        for (key, soft) in SOFT
            .map(|k| (k, true))
            .into_iter()
            .chain(HARD_ONLY.map(|k| (k, false)))
        {
            let went = route(state, set, &KeyAsked::Key(key));
            assert_eq!(
                went,
                ruled(state, set, key, soft),
                "{key}, set {set}, in {state:?}"
            );
            hardware += usize::from(matches!(went, KeyRoute::Hardware(_)));
            checked += 1;
        }
        for key in BUTTONS {
            assert_eq!(
                route(state, set, &KeyAsked::Key(key)),
                KeyRoute::Runner(key, SentAs::DeviceButton),
                "{key}, set {set}, in {state:?}"
            );
            assert!(is_device_button(&KeyAsked::Key(key)));
            checked += 1;
        }
    }
    assert_eq!(checked, 140);
    assert_eq!(
        hardware, 9,
        "a hardware key only where the keyboard was set through smix and is reported connected"
    );
}

#[test]
fn the_ruling_written_out_for_tab_and_return() {
    use HardwareKeyboard::{Connected, NotConnected};
    use KeyboardDevice::{Physical, Simulator};
    let tab = KeyAsked::Key(KeyName::Tab);
    let ret = KeyAsked::Key(KeyName::Return);
    let chord = |k| KeyRoute::Hardware(Chord::of_key(k).unwrap());
    let soft_return = KeyRoute::Runner(KeyName::Return, SentAs::SoftwareKeyboard);
    let refused = KeyRoute::Refused;
    let on = |device, keyboard, set, asked| route(Some(&state(device, keyboard)), set, asked);

    assert_eq!(on(Simulator, Connected, true, &tab), chord(KeyName::Tab));
    assert_eq!(on(Simulator, Connected, true, &ret), chord(KeyName::Return));
    assert_eq!(
        on(Simulator, NotConnected, true, &tab),
        refused(NotPressed::SetNotConnected)
    );
    assert_eq!(
        on(Simulator, NotConnected, true, &ret),
        refused(NotPressed::SetNotConnected)
    );
    assert_eq!(
        on(Simulator, NotConnected, false, &tab),
        refused(NotPressed::NotConnected)
    );
    assert_eq!(on(Simulator, NotConnected, false, &ret), soft_return);
    assert_eq!(
        on(Simulator, Connected, false, &tab),
        refused(NotPressed::ConnectedNotSet)
    );
    assert_eq!(on(Simulator, Connected, false, &ret), soft_return);
    for set in [false, true] {
        assert_eq!(
            on(Physical, Connected, set, &tab),
            refused(NotPressed::Physical)
        );
        assert_eq!(on(Physical, Connected, set, &ret), soft_return);
        assert_eq!(
            route(None, set, &tab),
            KeyRoute::Runner(KeyName::Tab, SentAs::RunnerKey)
        );
    }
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
        let on = |device, keyboard, set| route(Some(&state(device, keyboard)), set, &asked);
        let refused = KeyRoute::Refused;
        assert_eq!(
            on(Simulator, Connected, true),
            KeyRoute::Hardware(Chord::try_from(&combo).unwrap())
        );
        assert_eq!(
            on(Simulator, NotConnected, true),
            refused(NotPressed::SetNotConnected)
        );
        assert_eq!(
            on(Simulator, Connected, false),
            refused(NotPressed::ConnectedNotSet)
        );
        assert_eq!(
            on(Simulator, NotConnected, false),
            refused(NotPressed::NotConnected)
        );
        checked += 4;
        for set in [false, true] {
            assert_eq!(
                route(None, set, &asked),
                refused(NotPressed::NoKeyboardState)
            );
            for keyboard in [Connected, NotConnected] {
                assert_eq!(on(Physical, keyboard, set), refused(NotPressed::Physical));
            }
            checked += 3;
        }
    }
    assert_eq!(checked, 50);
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
    let KeyRoute::Refused(why) = route(Some(&connected), true, &asked) else {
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
    assert_eq!(
        refusal(&tab, "tab", &NotPressed::SetNotConnected, Some(UDID)),
        format!(
            "pressing tab: a hardware keyboard was set on for this simulator through smix, and \
             the device now reports none connected, so the key is not pressed on either \
             keyboard. Set it again with `smix sim settings --device {UDID} \
             hardware-keyboard=on` and press tab again."
        )
    );
    assert_eq!(
        refusal(&combo, "cmd+a", &NotPressed::ConnectedNotSet, Some(UDID)),
        format!(
            "pressing cmd+a: this simulator reports a connected hardware keyboard that was not \
             set through smix, and smix presses hardware keys only on a keyboard set through \
             it; the software keyboard presses no key combination. Set it with `smix sim \
             settings --device {UDID} hardware-keyboard=on` and press cmd+a again."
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
fn every_way_a_key_is_sent_is_in_all_with_its_own_words() {
    // a way added to the enum stops this compiling until it is named here,
    // and then this fails until ALL holds it at that place
    let named = |s: SentAs| match s {
        SentAs::HardwareKey => (0, "hardware key"),
        SentAs::SoftwareKeyboard => (1, "software keyboard"),
        SentAs::DeviceButton => (2, "device button"),
        SentAs::RunnerKey => (3, "runner key"),
    };
    let got = SentAs::ALL.map(|s| (named(s), s.as_str()));
    assert_eq!(
        got.map(|((at, _), _)| at).as_slice(),
        [0, 1, 2, 3],
        "{got:?}"
    );
    assert!(got.iter().all(|((_, want), said)| want == said), "{got:?}");
}

//! Where a key press on an iPhone or iPad goes: a hardware key pressed
//! from the host, the software keyboard's key, a device button, or nowhere.
//!
//! A connected hardware keyboard is a state of the device the caller sets;
//! a key press never connects one.

use smix_input::{KeyCombo, KeyName};
use smix_runner_client::{HardwareKeyboard, KeyboardDevice, KeyboardState};
use smix_simctl::keyboard::Chord;

/// A key as it was asked for: one named key, or a key with modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAsked {
    /// One named key.
    Key(KeyName),
    /// A key with modifiers held.
    Combo(KeyCombo),
}

impl std::fmt::Display for KeyAsked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeyAsked::Key(key) => write!(f, "{key}"),
            KeyAsked::Combo(combo) => write!(f, "{combo}"),
        }
    }
}

impl std::str::FromStr for KeyAsked {
    type Err = String;

    /// `tab`, `Volume Up`, `shift+tab`: with a `+` a combination, without
    /// one a key name.
    fn from_str(s: &str) -> Result<Self, String> {
        if s.contains('+') {
            s.parse().map(KeyAsked::Combo)
        } else {
            KeyName::from_name(s)
                .map(KeyAsked::Key)
                .map_err(|e| e.to_string())
        }
    }
}

/// How a key was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentAs {
    /// A key of the connected hardware keyboard, pressed from the host.
    HardwareKey,
    /// The software keyboard's key, pressed by the runner.
    SoftwareKeyboard,
    /// A button of the device, pressed by the runner.
    DeviceButton,
    /// The runner's key press on a device that reports no keyboard state:
    /// an Apple TV's remote, an Apple Watch.
    RunnerKey,
}

impl SentAs {
    /// Every way, in declaration order.
    pub const ALL: [SentAs; 4] = [
        SentAs::HardwareKey,
        SentAs::SoftwareKeyboard,
        SentAs::DeviceButton,
        SentAs::RunnerKey,
    ];

    /// As a result spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            SentAs::HardwareKey => "hardware key",
            SentAs::SoftwareKeyboard => "software keyboard",
            SentAs::DeviceButton => "device button",
            SentAs::RunnerKey => "runner key",
        }
    }
}

/// Why a key is not pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotPressed {
    /// A simulator with no hardware keyboard connected, asked for a key
    /// its software keyboard does not have.
    NotConnected,
    /// A physical iPhone or iPad, asked for the same.
    Physical,
    /// A combination, on a device whose runner reports no keyboard state.
    NoKeyboardState,
    /// A combination naming a key no keyboard has; the sentence says which.
    NoSuchKey(String),
}

/// Where a key goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRoute {
    /// Pressed from the host on the simulator's hardware keyboard.
    Hardware(Chord),
    /// The runner's `/press-key`; `SentAs` says what that is on this device.
    Runner(KeyName, SentAs),
    /// Not pressed.
    Refused(NotPressed),
}

/// Where `asked` goes on a device whose keyboard state is `state`; `None`
/// is a runner that reports none.
#[must_use]
pub fn route(state: Option<&KeyboardState>, asked: &KeyAsked) -> KeyRoute {
    // not routed by the state yet: every key to the runner, as before
    let state: Option<&KeyboardState> = state.and(None);
    match asked {
        KeyAsked::Key(key) => route_key(state, *key),
        KeyAsked::Combo(combo) => route_combo(state, combo),
    }
}

/// Whether a key press of `asked` depends on the keyboard state at all: a
/// device button does not.
#[must_use]
pub fn is_device_button(asked: &KeyAsked) -> bool {
    match asked {
        KeyAsked::Key(key) => Chord::of_key(*key).is_none(),
        KeyAsked::Combo(_) => false,
    }
}

fn route_key(state: Option<&KeyboardState>, key: KeyName) -> KeyRoute {
    let Some(chord) = Chord::of_key(key) else {
        return KeyRoute::Runner(key, SentAs::DeviceButton);
    };
    let Some(state) = state else {
        return KeyRoute::Runner(key, SentAs::RunnerKey);
    };
    let without = match (state.device, state.hardware_keyboard) {
        (KeyboardDevice::Simulator, HardwareKeyboard::Connected) => {
            return KeyRoute::Hardware(chord);
        }
        (KeyboardDevice::Simulator, HardwareKeyboard::NotConnected) => NotPressed::NotConnected,
        // a keyboard connected to a phone is its owner's; pressing it is not measured
        (
            KeyboardDevice::Physical,
            HardwareKeyboard::Connected | HardwareKeyboard::NotConnected,
        ) => NotPressed::Physical,
    };
    match key {
        KeyName::Return | KeyName::Space | KeyName::Delete => {
            KeyRoute::Runner(key, SentAs::SoftwareKeyboard)
        }
        KeyName::Tab
        | KeyName::Escape
        | KeyName::ArrowUp
        | KeyName::ArrowDown
        | KeyName::ArrowLeft
        | KeyName::ArrowRight => KeyRoute::Refused(without),
        KeyName::Home | KeyName::Lock | KeyName::VolumeUp | KeyName::VolumeDown | KeyName::Back => {
            KeyRoute::Runner(key, SentAs::DeviceButton)
        }
    }
}

fn route_combo(state: Option<&KeyboardState>, combo: &KeyCombo) -> KeyRoute {
    let Some(state) = state else {
        return KeyRoute::Refused(NotPressed::NoKeyboardState);
    };
    match (state.device, state.hardware_keyboard) {
        (KeyboardDevice::Simulator, HardwareKeyboard::Connected) => match Chord::try_from(combo) {
            Ok(chord) => KeyRoute::Hardware(chord),
            Err(which) => KeyRoute::Refused(NotPressed::NoSuchKey(which)),
        },
        (KeyboardDevice::Simulator, HardwareKeyboard::NotConnected) => {
            KeyRoute::Refused(NotPressed::NotConnected)
        }
        (
            KeyboardDevice::Physical,
            HardwareKeyboard::Connected | HardwareKeyboard::NotConnected,
        ) => KeyRoute::Refused(NotPressed::Physical),
    }
}

/// The command that connects a hardware keyboard to the simulator `udid`.
#[must_use]
pub fn connect_command(udid: Option<&str>) -> String {
    format!(
        "smix sim settings --device {} hardware-keyboard=on",
        udid.unwrap_or("<udid>")
    )
}

/// The sentence for a key that is not pressed: what was asked, why not,
/// and the command that makes it possible.
#[must_use]
pub fn refusal(asked: &KeyAsked, why: &NotPressed, udid: Option<&str>) -> String {
    let lacks = match asked {
        KeyAsked::Key(key) => format!("the software keyboard has no {key} key"),
        KeyAsked::Combo(_) => "the software keyboard presses no key combination".to_string(),
    };
    match why {
        NotPressed::NotConnected => format!(
            "pressing {asked}: this simulator has no hardware keyboard connected, and {lacks}. \
             Connect one with `{}` and press {asked} again.",
            connect_command(udid)
        ),
        NotPressed::Physical => format!(
            "pressing {asked}: this is a physical iPhone or iPad, and {lacks}. Pressing a \
             hardware key on a physical device is not measured, so smix does not press one. On \
             an iOS simulator, `{}` connects a hardware keyboard and {asked} is pressed from \
             the host.",
            connect_command(None)
        ),
        NotPressed::NoKeyboardState => format!(
            "pressing {asked}: this device's runner reports no keyboard state (an Apple TV, an \
             Apple Watch, an Apple Vision Pro, or a runner without the /keyboard-state route), \
             so there is no hardware keyboard to press a key combination on. A combination is \
             pressed on an iPhone or iPad simulator after `{}`, and on Android.",
            connect_command(None)
        ),
        NotPressed::NoSuchKey(which) => format!("pressing {asked}: {which}."),
    }
}

#[cfg(test)]
mod tests;

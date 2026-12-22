//! Where a key press on an iPhone or iPad goes: a hardware key pressed
//! from the host, the software keyboard's key, a device button, or nowhere.
//!
//! A connected hardware keyboard is a state of the device the caller sets
//! through smix; a key press never connects one, and a keyboard the device
//! reports that was not set through smix is not pressed.

use smix_input::platform_refusal::NO_KEYBOARD_FOR_A_COMBINATION;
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
    /// A simulator that reports a connected keyboard nobody set through
    /// smix, asked for the same.
    ConnectedNotSet,
    /// A simulator whose keyboard was set on through smix and that now
    /// reports none connected.
    SetNotConnected,
    /// A physical iPhone or iPad, asked for the same.
    Physical,
    /// A combination, on a device whose runner reports no keyboard state.
    NoKeyboardState,
    /// A combination naming a key no keyboard has; the sentence says which.
    NoSuchKey(String),
}

impl NotPressed {
    /// Whose failure the refusal is. A key the device's keyboard has no
    /// way to take is the flow's to connect a keyboard for or not ask; a
    /// keyboard smix set on and the device no longer reports is the
    /// device's; a runner with no keyboard state is the host's to update.
    #[must_use]
    pub fn cause(&self) -> smix_error::Cause {
        match self {
            NotPressed::NotConnected
            | NotPressed::ConnectedNotSet
            | NotPressed::Physical
            | NotPressed::NoSuchKey(_) => smix_error::Cause::Flow,
            NotPressed::SetNotConnected => smix_error::Cause::Device,
            NotPressed::NoKeyboardState => smix_error::Cause::Host,
        }
    }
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
/// is a runner that reports none. `set` is whether the caller connected a
/// hardware keyboard to this simulator through smix: only then is a key a
/// hardware key, and only while the device reports one connected.
#[must_use]
pub fn route(state: Option<&KeyboardState>, set: bool, asked: &KeyAsked) -> KeyRoute {
    match asked {
        KeyAsked::Key(key) => route_key(state, set, *key),
        KeyAsked::Combo(combo) => route_combo(state, set, combo),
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

/// What a keyboard key meets on a device that reports its keyboard state.
enum Keyboard {
    /// A hardware keyboard set through smix and reported connected.
    Hardware,
    /// The software keyboard: its own keys are pressed, any other key is
    /// refused for this reason.
    Software(NotPressed),
    /// No keyboard smix presses: every key is refused for this reason.
    Neither(NotPressed),
}

fn keyboard(state: &KeyboardState, set: bool) -> Keyboard {
    match (state.device, set, state.hardware_keyboard) {
        (KeyboardDevice::Simulator, true, HardwareKeyboard::Connected) => Keyboard::Hardware,
        // what was set is no longer so: pressing either keyboard would be a guess
        (KeyboardDevice::Simulator, true, HardwareKeyboard::NotConnected) => {
            Keyboard::Neither(NotPressed::SetNotConnected)
        }
        (KeyboardDevice::Simulator, false, HardwareKeyboard::NotConnected) => {
            Keyboard::Software(NotPressed::NotConnected)
        }
        (KeyboardDevice::Simulator, false, HardwareKeyboard::Connected) => {
            Keyboard::Software(NotPressed::ConnectedNotSet)
        }
        // a keyboard connected to a phone is its owner's; pressing it is not measured
        (
            KeyboardDevice::Physical,
            true | false,
            HardwareKeyboard::Connected | HardwareKeyboard::NotConnected,
        ) => Keyboard::Software(NotPressed::Physical),
    }
}

fn route_key(state: Option<&KeyboardState>, set: bool, key: KeyName) -> KeyRoute {
    let Some(chord) = Chord::of_key(key) else {
        return KeyRoute::Runner(key, SentAs::DeviceButton);
    };
    let Some(state) = state else {
        return KeyRoute::Runner(key, SentAs::RunnerKey);
    };
    let without = match keyboard(state, set) {
        Keyboard::Hardware => return KeyRoute::Hardware(chord),
        Keyboard::Neither(why) => return KeyRoute::Refused(why),
        Keyboard::Software(without) => without,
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

fn route_combo(state: Option<&KeyboardState>, set: bool, combo: &KeyCombo) -> KeyRoute {
    let Some(state) = state else {
        return KeyRoute::Refused(NotPressed::NoKeyboardState);
    };
    match keyboard(state, set) {
        Keyboard::Hardware => match Chord::try_from(combo) {
            Ok(chord) => KeyRoute::Hardware(chord),
            Err(which) => KeyRoute::Refused(NotPressed::NoSuchKey(which)),
        },
        Keyboard::Software(why) | Keyboard::Neither(why) => KeyRoute::Refused(why),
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

/// The sentence for a key that is not pressed: what was asked, named `typed`
/// as the caller named it, why not, and the command that makes it possible.
#[must_use]
pub fn refusal(asked: &KeyAsked, typed: &str, why: &NotPressed, udid: Option<&str>) -> String {
    let lacks = match asked {
        KeyAsked::Key(key) => format!("the software keyboard has no {key} key"),
        KeyAsked::Combo(_) => "the software keyboard presses no key combination".to_string(),
    };
    match why {
        NotPressed::NotConnected => format!(
            "pressing {typed}: this simulator has no hardware keyboard connected, and {lacks}. \
             Connect one with `{}` and press {typed} again.",
            connect_command(udid)
        ),
        NotPressed::ConnectedNotSet => format!(
            "pressing {typed}: this simulator reports a connected hardware keyboard that was \
             not set through smix, and smix presses hardware keys only on a keyboard set \
             through it; {lacks}. Set it with `{}` and press {typed} again.",
            connect_command(udid)
        ),
        NotPressed::SetNotConnected => format!(
            "pressing {typed}: a hardware keyboard was set on for this simulator through smix, \
             and the device now reports none connected, so the key is not pressed on either \
             keyboard. Set it again with `{}` and press {typed} again.",
            connect_command(udid)
        ),
        NotPressed::Physical => format!(
            "pressing {typed}: this is a physical iPhone or iPad, and {lacks}. Pressing a \
             hardware key on a physical device is not measured, so smix does not press one. On \
             an iOS simulator, `{}` connects a hardware keyboard and {typed} is pressed from \
             the host.",
            connect_command(None)
        ),
        NotPressed::NoKeyboardState => format!(
            "pressing {typed}: this device's runner reports no keyboard state (an Apple TV, an \
             Apple Watch, an Apple Vision Pro, or a runner without the /keyboard-state route), \
             so {NO_KEYBOARD_FOR_A_COMBINATION}. A combination is \
             pressed on an iPhone or iPad simulator after `{}`, and on Android.",
            connect_command(None)
        ),
        NotPressed::NoSuchKey(which) => format!("pressing {typed}: {which}."),
    }
}

#[cfg(test)]
mod tests;

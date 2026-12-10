//! Keys pressed together, as a hardware keyboard sends them.

use std::str::FromStr;

use smix_input::{ComboKey, KeyCombo, KeyName};

/// Keys pressed together, by USB HID usage: modifiers first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub(super) usages: Vec<u32>,
    spelled: String,
}

impl Chord {
    /// As it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.spelled
    }

    /// The one key `key` is on a keyboard. `None` for a device button.
    #[must_use]
    pub fn of_key(key: KeyName) -> Option<Chord> {
        Some(Chord {
            usages: vec![key.hid_usage()?],
            spelled: key.as_str().to_string(),
        })
    }
}

/// The four modifiers, in the order they go down.
const MODIFIERS: [(&str, u32); 4] = [
    ("ctrl", 0xE0),
    ("shift", 0xE1),
    ("alt", 0xE2),
    ("cmd", 0xE3),
];

fn modifier(name: &str) -> Option<u32> {
    MODIFIERS.iter().find(|(n, _)| *n == name).map(|(_, u)| *u)
}

impl TryFrom<&KeyCombo> for Chord {
    type Error = String;

    /// `combo`'s modifiers, then its key.
    fn try_from(combo: &KeyCombo) -> Result<Chord, String> {
        let [ctrl, shift, alt, cmd] = MODIFIERS;
        let mut usages: Vec<u32> = [
            (combo.ctrl, ctrl),
            (combo.shift, shift),
            (combo.alt, alt),
            (combo.meta, cmd),
        ]
        .into_iter()
        .filter_map(|(held, (_, usage))| held.then_some(usage))
        .collect();
        usages.push(
            combo
                .key
                .hid_usage()
                .ok_or_else(|| format!("{} in {combo} is not a key on a keyboard", combo.key))?,
        );
        Ok(Chord {
            usages,
            spelled: combo.to_string(),
        })
    }
}

/// A key named alone: a keyboard key by any of its names (`delete` is the
/// key that deletes backwards, as `press-key delete` is), else a letter, a
/// digit or f1–f12.
fn key_usage(name: &str) -> Option<u32> {
    if let Ok(key) = KeyName::from_name(name) {
        return key.hid_usage();
    }
    ComboKey::from_name(name)?.hid_usage()
}

impl FromStr for Chord {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let spelled = s.to_ascii_lowercase();
        let mut parts: Vec<&str> = spelled.split('+').collect();
        let key = parts.pop().unwrap_or_default();
        let mut usages = Vec::new();
        for m in &parts {
            usages.push(modifier(m).ok_or_else(|| unknown(s))?);
        }
        usages.push(key_usage(key).ok_or_else(|| unknown(s))?);
        Ok(Self { usages, spelled })
    }
}

fn unknown(s: &str) -> String {
    let keys: Vec<&str> = KeyName::ALL
        .iter()
        .filter(|k| k.hid_usage().is_some())
        .map(|k| k.as_str())
        .collect();
    let modifiers: Vec<&str> = MODIFIERS.iter().map(|(n, _)| *n).collect();
    format!(
        "unknown key {s:?}: use {}, a letter a–z, a digit or f1–f12, with {} before it and `+` \
         between, as in shift+tab",
        keys.join(", "),
        modifiers.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_holds_its_modifiers_before_its_key() {
        assert_eq!(
            "Shift+Tab".parse::<Chord>().unwrap().usages,
            vec![0xE1, 0x2B]
        );
        assert_eq!(
            "cmd+shift+a".parse::<Chord>().unwrap().usages,
            vec![0xE3, 0xE1, 0x04]
        );
        assert_eq!("down".parse::<Chord>().unwrap().usages, vec![0x51]);
        assert_eq!("z".parse::<Chord>().unwrap().usages, vec![0x1D]);
        assert_eq!("7".parse::<Chord>().unwrap().usages, vec![0x24]);
        assert_eq!("ctrl+f5".parse::<Chord>().unwrap().usages, vec![0xE0, 0x3E]);
    }

    #[test]
    fn delete_named_alone_deletes_backwards() {
        assert_eq!("delete".parse::<Chord>().unwrap().usages, vec![0x2A]);
        assert_eq!("backspace".parse::<Chord>().unwrap().usages, vec![0x2A]);
        assert_eq!(
            Chord::of_key(KeyName::Delete).unwrap().usages,
            vec![0x2A],
            "the same key `press-key delete` presses"
        );
    }

    #[test]
    fn what_is_not_a_key_is_refused_with_the_list() {
        for bad in [
            "",
            "tabs",
            "tab+shift",
            "shift",
            "shift+",
            "é",
            "hyper+a",
            "home",
            "f13",
        ] {
            let e = bad.parse::<Chord>().unwrap_err();
            assert!(e.contains("tab") && e.contains("shift+tab"), "{bad:?}: {e}");
        }
    }

    #[test]
    fn every_keyboard_key_name_is_a_chord_and_no_device_button_is() {
        let mut keys = 0;
        let mut buttons = 0;
        for key in KeyName::ALL {
            match Chord::of_key(key) {
                Some(chord) => {
                    keys += 1;
                    assert_eq!(chord.usages.len(), 1, "{key}");
                    assert_eq!(chord.as_str(), key.as_str());
                    assert_eq!(
                        key.as_str().parse::<Chord>().unwrap().usages,
                        chord.usages,
                        "{key} written is {key} named"
                    );
                }
                None => buttons += 1,
            }
        }
        assert_eq!((keys, buttons), (9, 5));
    }

    #[test]
    fn a_combination_is_its_modifiers_in_order_then_its_key() {
        let chord = |s: &str| Chord::try_from(&s.parse::<KeyCombo>().unwrap()).unwrap();
        assert_eq!(chord("shift+tab").usages, vec![0xE1, 0x2B]);
        assert_eq!(chord("shift+tab").as_str(), "shift+tab");
        assert_eq!(
            chord("meta+alt+shift+ctrl+a").usages,
            vec![0xE0, 0xE1, 0xE2, 0xE3, 0x04],
            "each modifier has its own usage"
        );
        assert_eq!(chord("cmd+a").usages, vec![0xE3, 0x04]);
        assert_eq!(chord("ctrl+delete").usages, vec![0xE0, 0x4C]);
        assert_eq!(chord("alt+backspace").usages, vec![0xE2, 0x2A]);
        assert_eq!(chord("ctrl+0").usages, vec![0xE0, 0x27]);
        assert_eq!(chord("alt+f12").usages, vec![0xE2, 0x45]);
        // every key a combination can name is on the keyboard
        let named = [
            "enter",
            "tab",
            "space",
            "escape",
            "backspace",
            "delete",
            "up",
            "down",
            "left",
            "right",
        ];
        let names = ('a'..='z')
            .chain('0'..='9')
            .map(String::from)
            .chain((1..=12).map(|n| format!("f{n}")))
            .chain(named.map(String::from));
        let mut pressed = 0;
        for name in names {
            assert_eq!(chord(&format!("ctrl+{name}")).usages.len(), 2, "{name}");
            pressed += 1;
        }
        assert_eq!(pressed, 58);
    }

    #[test]
    fn a_key_no_keyboard_has_is_refused_by_name() {
        let combo = KeyCombo {
            ctrl: true,
            shift: false,
            alt: false,
            meta: false,
            key: ComboKey::F(13),
        };
        assert_eq!(
            Chord::try_from(&combo).unwrap_err(),
            "f13 in ctrl+f13 is not a key on a keyboard"
        );
    }
}

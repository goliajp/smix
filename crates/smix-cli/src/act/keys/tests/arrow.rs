use super::{said, state};
use crate::act::keys::pressed_on_ios;
use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, KeyAsks, KeyPressed};
use smix_input::KeyName;

/// An arrow key where the keyboard state was read before it: answered at
/// once with its kind, and no `lookedMs`.
#[test]
fn an_arrow_read_around_says_it_has_no_read_back() {
    let why = "an arrow key has no read-back: it may move a caret, a selection or nothing";
    let pressed = KeyPressed {
        sent_as: SentAs::HardwareKey,
        before: Some(state(Some("hk_one"))),
        after: AfterKey::NotAsked,
        hardware_keyboard_set: true,
        asks: KeyAsks::of(&KeyAsked::Key(KeyName::ArrowDown)),
        looked: None,
    };
    let got = said(&pressed_on_ios(None, &pressed));
    assert_eq!(got["verified"], false, "{got}");
    assert_eq!(got["why"], why, "{got}");
    assert!(got.get("lookedMs").is_none(), "{got}");
    assert_eq!(got["before"]["focused"]["identifier"], "hk_one", "{got}");
}

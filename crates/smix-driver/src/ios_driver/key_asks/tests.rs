use super::*;

use smix_input::{ComboKey, KeyCombo};
use smix_runner_client::{HardwareKeyboard, KeyboardDevice};
use std::cell::Cell;

fn state(focused: Option<&str>) -> KeyboardState {
    KeyboardState {
        hardware_keyboard: HardwareKeyboard::NotConnected,
        device: KeyboardDevice::Simulator,
        udid: None,
        focused: focused.map(|id| FocusedElement {
            identifier: id.into(),
            label: id.into(),
            role: "textField".into(),
        }),
        focus_read: true,
    }
}

#[test]
fn of_the_keys_only_tab_and_return_ask_that_the_focus_moves() {
    let mut focus = Vec::new();
    let mut nothing = Vec::new();
    for key in KeyName::ALL {
        match KeyAsks::of(&KeyAsked::Key(key)) {
            KeyAsks::FocusMoves => focus.push(key),
            KeyAsks::Nothing(why) => nothing.push((key, why)),
        }
    }
    assert_eq!(focus, [KeyName::Return, KeyName::Tab]);
    let arrows: Vec<KeyName> = nothing
        .iter()
        .filter(|(_, why)| *why == ARROW)
        .map(|(key, _)| *key)
        .collect();
    assert_eq!(
        arrows,
        [
            KeyName::ArrowUp,
            KeyName::ArrowDown,
            KeyName::ArrowLeft,
            KeyName::ArrowRight
        ]
    );
    assert_eq!(
        ARROW,
        "an arrow key has no read-back: it may move a caret, a selection or nothing"
    );
    // every key is in one of the two, and each why names a kind of key
    assert_eq!(focus.len() + nothing.len(), KeyName::ALL.len());
    assert_eq!(nothing.len(), 12);
    let buttons = nothing
        .iter()
        .filter(|(_, why)| *why == DEVICE_BUTTON)
        .count();
    assert_eq!(buttons, 4, "home, lock and the two volume buttons");
    assert!(
        nothing.contains(&(KeyName::Back, BACK_AS_KEY)),
        "{nothing:?}"
    );
    for (key, why) in &nothing {
        assert!(why.contains("has no read-back: "), "{key}: {why}");
    }
    let combo = KeyAsked::Combo(KeyCombo {
        ctrl: false,
        shift: true,
        alt: false,
        meta: false,
        key: ComboKey::Tab,
    });
    assert_eq!(KeyAsks::of(&combo), KeyAsks::FocusMoves);
}

#[test]
fn shift_tab_alone_of_the_combinations_asks_that_the_focus_moves() {
    let asks = |s: &str| KeyAsks::of(&KeyAsked::Combo(s.parse().expect("a combination")));
    assert_eq!(asks("shift+tab"), KeyAsks::FocusMoves);
    assert_eq!(asks("shift+ctrl+tab"), KeyAsks::Nothing(COMBINATION));
    assert_eq!(asks("cmd+a"), KeyAsks::Nothing(COMBINATION));
    assert_eq!(asks("ctrl+tab"), KeyAsks::Nothing(COMBINATION));
    assert_eq!(asks("shift+enter"), KeyAsks::Nothing(COMBINATION));
}

#[test]
fn the_focus_moved_when_another_element_or_none_has_it() {
    let field = state(Some("field"));
    assert_eq!(moved(&field, &state(Some("next"))), Ok(()));
    assert_eq!(moved(&field, &state(None)), Ok(()));
    assert_eq!(
        moved(&field, &field),
        Err(
            "the focused element is the same before and after the key (the textField \
             \"field\"), after looking until the 3 s bound; what else the key did is the \
             app's state"
                .into()
        )
    );
}

/// `until_moved` from `before`, over looks that each take two seconds and
/// read `reads` in turn, the last one again: what it ended on, and how many
/// looks it made.
async fn looked_over(
    before: &KeyboardState,
    reads: &[KeyboardState],
) -> (Result<(KeyboardState, Duration), String>, usize) {
    let looks = Cell::new(0);
    let look = || {
        let n = looks.get().min(reads.len() - 1);
        looks.set(looks.get() + 1);
        let read = reads[n].clone();
        async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            Ok(read)
        }
    };
    let last = until_moved(before, look).await;
    (last, looks.get())
}

#[tokio::test(start_paused = true)]
async fn a_focus_that_moved_at_the_second_look_says_how_long_it_looked() {
    let field = state(Some("field"));
    let (last, looks) = looked_over(&field, &[field.clone(), state(Some("next"))]).await;
    let (read, took) = last.expect("read");
    assert_eq!(read, state(Some("next")));
    assert_eq!(looks, 2);
    // two looks of two seconds and the rest between them
    assert_eq!(took, Duration::from_millis(4100));
}

#[tokio::test(start_paused = true)]
async fn a_focus_that_stayed_is_read_until_the_bound() {
    let field = state(Some("field"));
    let (last, looks) = looked_over(&field, std::slice::from_ref(&field)).await;
    let (read, took) = last.expect("read");
    assert_eq!(read, field);
    assert_eq!(looks, 2);
    assert!(took >= looked::BOUND, "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn a_focus_not_read_before_the_key_is_read_once() {
    let mut unread_before = state(None);
    unread_before.focus_read = false;
    let (last, looks) = looked_over(&unread_before, &[state(Some("next"))]).await;
    assert!(last.is_ok());
    assert_eq!(looks, 1);
}

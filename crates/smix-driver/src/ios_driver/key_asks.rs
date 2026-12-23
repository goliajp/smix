//! What a key asks of the device that can be read back afterwards.
//!
//! tab, return and shift+tab move the focus to another element in a form,
//! and the focused element is read until it is another one or the bound has
//! passed. No other key or combination has an effect the focused element
//! shows: an arrow key may move a caret, a selection or nothing. Those are
//! answered at once, unverified, with why for their kind of key, and nothing
//! is waited for.

use std::time::Duration;

use crate::key_route::KeyAsked;
use crate::looked;
use smix_input::{ComboKey, KeyName};
use smix_runner_client::{FocusedElement, KeyboardState};

/// What a key asks that can be read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAsks {
    /// The focused element is another one after the key.
    FocusMoves,
    /// Nothing that can be read back: why, naming the kind of key.
    Nothing(&'static str),
}

/// Why an arrow key is not verified.
pub const ARROW: &str =
    "an arrow key has no read-back: it may move a caret, a selection or nothing";
/// Why delete is not verified.
pub const DELETE: &str =
    "a delete key has no read-back: it may remove a character, a selection or nothing";
/// Why space is not verified.
pub const SPACE: &str =
    "a space key has no read-back: it may type a space, press the focused control or nothing";
/// Why escape is not verified.
pub const ESCAPE: &str =
    "an escape key has no read-back: it may dismiss something, cancel an edit or nothing";
/// Why home, lock and the volume buttons are not verified.
pub const DEVICE_BUTTON: &str = "a device button has no read-back: it acts on the device and \
     not on the focused element";
/// Why back is not verified as a key, and where it is.
pub const BACK_AS_KEY: &str = "back as a key has no read-back: back_saying presses it and \
     reads what the runner saw of the screen after it";
/// Why `press_key_saying` does not press back.
pub(crate) const BACK_REFUSED: &str = "back is pressed with back_saying or press_key_read, which \
     read what the runner saw of the screen after it; a key's answer has no place for that, so \
     back is not pressed here";
/// Why a key pressed with modifiers held is not verified.
pub const COMBINATION: &str = "a key pressed with modifiers held has no read-back: it may run \
     a key command of the app, move the focus or nothing";

impl KeyAsks {
    /// What `asked` asks that can be read back.
    #[must_use]
    pub fn of(asked: &KeyAsked) -> Self {
        match asked {
            KeyAsked::Key(key) => of_key(*key),
            // shift+tab is tab's move, backwards
            KeyAsked::Combo(c)
                if c.key == ComboKey::Tab && c.shift && !c.ctrl && !c.alt && !c.meta =>
            {
                KeyAsks::FocusMoves
            }
            KeyAsked::Combo(_) => KeyAsks::Nothing(COMBINATION),
        }
    }
}

fn of_key(key: KeyName) -> KeyAsks {
    match key {
        KeyName::Tab | KeyName::Return => KeyAsks::FocusMoves,
        KeyName::ArrowUp | KeyName::ArrowDown | KeyName::ArrowLeft | KeyName::ArrowRight => {
            KeyAsks::Nothing(ARROW)
        }
        KeyName::Delete => KeyAsks::Nothing(DELETE),
        KeyName::Space => KeyAsks::Nothing(SPACE),
        KeyName::Escape => KeyAsks::Nothing(ESCAPE),
        KeyName::Home | KeyName::Lock | KeyName::VolumeUp | KeyName::VolumeDown => {
            KeyAsks::Nothing(DEVICE_BUTTON)
        }
        KeyName::Back => KeyAsks::Nothing(BACK_AS_KEY),
    }
}

/// Whether `a` and `b` are one element: by identifier where both have one,
/// so a label that changed on it is no other element.
fn same_element(a: &FocusedElement, b: &FocusedElement) -> bool {
    if !a.identifier.is_empty() && !b.identifier.is_empty() {
        a.identifier == b.identifier
    } else {
        a == b
    }
}

fn unread(when: &str) -> String {
    format!(
        "the focused element could not be read {when} the key (the read was skipped, the app \
         was not in front, or its elements could not be read), so whether the key moved the \
         focus is not known"
    )
}

/// Whether the focused element read in `after` is another one than in
/// `before`; `Err` says it stayed, and on what, or that it was not read.
/// One that stayed was read until the bound, and the sentence names it.
pub(crate) fn moved(before: &KeyboardState, after: &KeyboardState) -> Result<(), String> {
    if !before.focus_read {
        return Err(unread("before"));
    }
    if !after.focus_read {
        return Err(unread("after"));
    }
    let same = match (&before.focused, &after.focused) {
        (Some(a), Some(b)) if same_element(a, b) => b.to_string(),
        (None, None) => "nothing is focused".into(),
        (Some(_), Some(_)) | (Some(_), None) | (None, Some(_)) => return Ok(()),
    };
    let stayed = looked::for_the_bound(format_args!(
        "the focused element is the same before and after the key ({same}),"
    ));
    Err(format!(
        "{stayed}; what else the key did is the app's state"
    ))
}

/// Read the keyboard state with `look` until the focused element is
/// another one than in `before`, or the bound has passed: the last state
/// read and how long the looking took. A focus that was not read before
/// the key cannot be seen to move, so it is read once. A read that fails
/// ends the looking with why.
pub(crate) async fn until_moved<Fut>(
    before: &KeyboardState,
    look: impl FnMut() -> Fut,
) -> Result<(KeyboardState, Duration), String>
where
    Fut: std::future::Future<Output = Result<KeyboardState, String>>,
{
    let done = |after: &KeyboardState| !before.focus_read || moved(before, after).is_ok();
    let last = looked::until(look, done).await?;
    Ok((last.read, last.took))
}

#[cfg(test)]
mod tests;

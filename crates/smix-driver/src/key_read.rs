//! A key pressed on either platform, and what was read around it.
//!
//! back is pressed through the runner's back, which looks at the screen
//! after it and names the reading that settled it. On an iPhone or iPad
//! every other key goes where the device's keyboard state says, and the
//! focus is read around it; on Android nothing is read around any other key.

use crate::key_route::KeyAsked;
use crate::looked::Unverified;
use crate::{Driver, KeyPressed};
use smix_input::KeyName;
use smix_input::unread::PRESS_KEY;
use smix_selector_resolver::failure::ExpectationFailure;

/// What a key press read around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRead {
    /// A key on an iPhone or iPad other than back: how it was sent and the
    /// keyboard state read around it.
    Key(Box<KeyPressed>),
    /// back, and what the runner said it saw after it.
    Back(BackPressed),
    /// A key on Android other than back: nothing is read around it.
    Nothing,
}

/// A back press, and which of the runner's readings it named as the one
/// that settled it (`settledBy`); `None` from a runner that does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackPressed {
    /// The runner's word for the reading that settled the press.
    pub settled_by: Option<String>,
}

impl BackPressed {
    /// Whether the press was seen to go back: only a title or a screen the
    /// runner saw change is. `Err` says why not, with the runner's word.
    pub fn seen(&self) -> Result<(), Unverified> {
        match self.settled_by.as_deref() {
            Some("titleChanged" | "screenChanged") => Ok(()),
            // the runner watched until its deadline and nothing changed
            Some("gaveUp") => Err(Unverified::unread(
                "the runner saw no change until its deadline passed after the back press \
                 (gaveUp), so a press that went nowhere cannot be told from nothing to go back to",
            )),
            Some(other) => Err(Unverified::unread(format!(
                "the runner did not see the screen change after the back press: it settled by {other}"
            ))),
            None => Err(Unverified::unread(
                "the runner did not say what it saw after the back press",
            )),
        }
    }
}

impl KeyRead {
    /// Whether the press was seen to do what it asks: back as
    /// [`BackPressed::seen`] judges it, any other key by the focused element
    /// read after it being another one than before.
    pub fn seen(&self) -> Result<(), Unverified> {
        let pressed = match self {
            Self::Back(back) => return back.seen(),
            Self::Key(pressed) => pressed.focus_moved(),
            Self::Nothing => None,
        };
        match pressed {
            Some(Ok(())) => Ok(()),
            Some(Err(stayed)) => Err(Unverified::unread(stayed)),
            None => Err(Unverified::unread(PRESS_KEY)),
        }
    }
}

/// Press `asked` with `driver`, and say what was read around it. `typed`
/// is the key as the caller named it, and how a refusal names it.
pub async fn press_key_read(
    driver: &dyn Driver,
    asked: &KeyAsked,
    typed: &str,
) -> Result<KeyRead, ExpectationFailure> {
    if *asked == KeyAsked::Key(KeyName::Back) {
        let settled_by = driver.back_saying().await?;
        return Ok(KeyRead::Back(BackPressed { settled_by }));
    }
    if let Some(ios) = driver.as_ios_driver() {
        return ios
            .press_key_saying(asked, typed)
            .await
            .map(|pressed| KeyRead::Key(Box::new(pressed)));
    }
    match asked {
        KeyAsked::Key(key) => driver.press_key(*key).await,
        KeyAsked::Combo(combo) => driver.press_key_combo(combo).await,
    }
    .map(|()| KeyRead::Nothing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(word: Option<&str>) -> Result<(), Unverified> {
        BackPressed {
            settled_by: word.map(String::from),
        }
        .seen()
    }

    #[test]
    fn only_a_screen_the_runner_saw_change_is_a_back_press_seen() {
        for word in ["titleChanged", "screenChanged"] {
            assert_eq!(seen(Some(word)), Ok(()), "{word}");
        }
        let mut unseen = 0;
        for word in ["noIdentity", "sustainedAbsence", "anything else"] {
            let why = seen(Some(word)).expect_err(word);
            assert_eq!(
                why.why(),
                format!(
                    "the runner did not see the screen change after the back press: it settled \
                     by {word}"
                )
            );
            unseen += 1;
        }
        assert_eq!(unseen, 3);
        assert_eq!(
            seen(None).expect_err("not said").why(),
            "the runner did not say what it saw after the back press"
        );
    }

    #[test]
    fn a_back_press_that_gave_up_says_what_it_cannot_tell_apart() {
        let not = seen(Some("gaveUp")).expect_err("nothing was seen to change");
        assert_eq!(not.whose(), None);
        assert_eq!(
            not.why(),
            "the runner saw no change until its deadline passed after the back press (gaveUp), \
             so a press that went nowhere cannot be told from nothing to go back to"
        );
    }
}

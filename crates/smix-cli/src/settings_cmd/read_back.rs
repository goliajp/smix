//! Reading a change back: every setting is read until each one asked for
//! reads as asked, or has stopped on another value.

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;

use super::hardware_keyboard;
use super::key::{Key, Platform, Value};
use crate::outcome::looked;

/// Every setting as it reads once `asked` was set over `now`, what reading
/// the hardware keyboard said beside its value, and each setting asked for
/// that does not read as asked.
pub(super) async fn read_back(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
    now: &BTreeMap<Key, Value>,
) -> Result<
    (
        BTreeMap<Key, Value>,
        hardware_keyboard::KeyboardRead,
        Vec<String>,
    ),
    crate::CliError,
> {
    // a setting the device takes a moment to show is read until it shows;
    // one the device rounds comes to rest on another value, and two looks
    // in a row reading that value are the answer
    type Read = (BTreeMap<Key, Value>, hardware_keyboard::KeyboardRead);
    let agree = |a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(a), Some(b)) => a.agrees(b),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    };
    let as_asked = |(after, _): &Read| {
        let reads_otherwise =
            |(k, want): &(Key, Value)| after.get(k).is_some_and(|got| !want.agrees(got));
        !asked.iter().any(reads_otherwise)
    };
    // only a setting that does not read as asked can still be on its way
    let as_before = |(after, _): &Read| {
        asked.iter().any(|(k, want)| {
            let got = after.get(k);
            !got.is_some_and(|got| want.agrees(got)) && agree(now.get(k), got)
        })
    };
    let same = |(a, _): &Read, (b, _): &Read| asked.iter().all(|(k, _)| agree(a.get(k), b.get(k)));
    let ((after, keyboard), ended) = looked::until_settled(
        || super::read(simctl, platform, id),
        as_asked,
        as_before,
        same,
    )
    .await?;
    let missed = asked
        .iter()
        .filter_map(|(k, want)| missed_words(*k, want, after.get(k), &keyboard, ended))
        .collect();
    Ok((after, keyboard, missed))
}

/// What a change says of a setting that does not read as asked, as the
/// looking `ended`; `None` where it does. The hardware keyboard reads as asked only when the
/// device was read and agrees: `keyboard` is what its read said besides.
pub(super) fn missed_words(
    key: Key,
    want: &Value,
    read: Option<&Value>,
    keyboard: &hardware_keyboard::KeyboardRead,
    ended: looked::Ended,
) -> Option<String> {
    let asked = format!("{} was set to {}", key.name(), want.words());
    let (unread, note) = if key == Key::HardwareKeyboard {
        (keyboard.unread.as_deref(), keyboard.note.as_deref())
    } else {
        (None, None)
    };
    match (read, unread, note) {
        (Some(got), _, None) if want.agrees(got) => None,
        (Some(got), _, Some(note)) if want.agrees(got) => Some(format!("{asked}, and {note}")),
        (Some(_), _, Some(note)) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked}, and {note},"),
        )),
        (Some(got), _, None) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked} and reads {},", got.words()),
        )),
        (None, Some(why), _) => Some(format!("{asked} and was not read back: {why}")),
        (None, None, _) => Some(format!("{asked} and reads nothing")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::looked::Ended;

    /// A keyboard asked on that came to rest off, with what the device
    /// said beside it: the note and the two looks both in the sentence.
    /// Judged here, not driven end to end: the command connects the
    /// keyboard through CoreSimulator itself, which no stand-in reaches.
    #[test]
    fn a_keyboard_that_came_to_rest_otherwise_says_its_note_and_the_two_looks() {
        let (off, noted) = hardware_keyboard::said("U", Ok(false), Ok(true));
        let note = noted
            .note
            .clone()
            .expect("the device reports a keyboard smix did not set");
        let on = Value::Bool(true);
        assert_eq!(
            missed_words(
                Key::HardwareKeyboard,
                &on,
                off.map(Value::Bool).as_ref(),
                &noted,
                Ended::Settled
            ),
            Some(format!(
                "hardware-keyboard was set to on, and {note}, and read the same at two looks \
                 in a row"
            ))
        );
    }
}

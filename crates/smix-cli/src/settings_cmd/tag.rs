//! Language tags and weekday words, as the settings table writes them.

use super::key::Value;

pub(crate) const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// A language tag's language and script as a setting's value, its region
/// left off.
pub(crate) fn language(tag: &str) -> Option<Value> {
    smix_target::environment::tag::language(tag).map(Value::Text)
}

pub(crate) use smix_target::environment::tag::region;

/// The day `n` (1 Sunday … 7 Saturday) as a word, and back.
pub(crate) fn weekday_word(n: u8) -> Option<&'static str> {
    WEEKDAYS.get(usize::from(n).checked_sub(1)?).copied()
}

pub(crate) fn weekday_number(word: &str) -> Option<u8> {
    WEEKDAYS
        .iter()
        .position(|d| *d == word)
        .and_then(|i| u8::try_from(i + 1).ok())
}

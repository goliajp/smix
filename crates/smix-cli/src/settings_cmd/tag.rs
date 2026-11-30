//! Language tags and weekday words, as the settings table writes them.

use super::key::Value;

pub(crate) const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// A language tag's language and script, its region left off: `ja-JP` is
/// `ja`, `zh-Hans-CN` is `zh-Hans`.
pub(crate) fn language(tag: &str) -> Option<Value> {
    let parts: Vec<&str> = tag.split(['-', '_']).collect();
    let first = parts
        .first()
        .filter(|p| (2..=3).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphabetic()))?;
    let script = parts.get(1).filter(|p| p.len() == 4);
    Some(Value::Text(match script {
        Some(s) => format!("{}-{s}", first.to_ascii_lowercase()),
        None => first.to_ascii_lowercase(),
    }))
}

/// A language tag's region, when it carries one: `ja-JP` → `JP`.
pub(crate) fn region(tag: &str) -> Option<String> {
    tag.split(['-', '_'])
        .skip(1)
        .find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
}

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

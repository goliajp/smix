//! The key-events option as each surface spells it.

use smix_driver::Platform;
use smix_selector_resolver::failure::ExpectationFailure;

/// `failure` with a hint that names the key-events option as the caller's
/// surface spells it (`option`, as "pass --force-key-events"), or that
/// leaves it out where the caller has none to give (`None`). On Android the
/// option does not change whether the focus is checked, so the hint for a
/// field that was tapped names none; the one for a typing step that names no
/// field says so itself. A hint that does not name the option is left as it is.
///
/// Call it before masking what was typed: the hint is made anew from words
/// of smix's own, whatever was masked in it before.
#[must_use]
pub fn key_events_hint(
    mut failure: ExpectationFailure,
    platform: Platform,
    option: Option<&str>,
) -> ExpectationFailure {
    crate::absence::name_focused_fill_option(&mut failure, option);
    failure.say_key_events_as(option.filter(|_| platform == Platform::Ios));
    failure
}

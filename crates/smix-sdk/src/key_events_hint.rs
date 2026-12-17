//! The key-events option as each surface spells it.

use smix_driver::Platform;
use smix_selector_resolver::failure::ExpectationFailure;

/// The words the driver's hint names the option with, for a field that was
/// tapped and did not take the focus.
const DRIVERS_WORDS: &str = "pass --force-key-events, which ";

/// `failure` with a hint that names the key-events option as the caller's
/// surface spells it (`option`, as "pass --force-key-events"). On Android the
/// option does not change whether the focus is checked, so the hint names
/// none. A hint that does not name the option is left as it is.
#[must_use]
pub fn key_events_hint(
    mut failure: ExpectationFailure,
    platform: Platform,
    option: &str,
) -> ExpectationFailure {
    let Some((before, _)) = failure
        .hint
        .as_deref()
        .and_then(|hint| hint.split_once(DRIVERS_WORDS))
    else {
        return failure;
    };
    let hint = match platform {
        Platform::Ios => format!(
            "{before}{option}: the keys are then sent even where the focus is not seen in the \
             field, so they can go to another field and old text may remain."
        ),
        // the option is the last sentence of the driver's hint
        Platform::Android => before
            .rsplit_once(" If ")
            .map_or(before, |(rest, _)| rest)
            .to_string(),
    };
    failure.hint = Some(hint);
    failure
}

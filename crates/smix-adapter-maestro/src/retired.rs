//! Environment variables a run no longer reads. One that is still set is
//! said, not passed over: whoever set it believes it does something.

use std::ffi::OsStr;

pub(crate) const TAP_OCR_POLL_MS: &str = "SMIX_TAP_OCR_POLL_MS";

/// Done once the process has said it; each passing run still lists it.
pub(crate) static SAID: std::sync::Once = std::sync::Once::new();

/// What a run says when [`TAP_OCR_POLL_MS`] is set; its value is not read.
pub(crate) fn notice(set: Option<&OsStr>) -> Option<String> {
    set.map(|_| {
        format!(
            "{TAP_OCR_POLL_MS} is set and no longer has any effect: since 27.0 a fallback \
             chain is walked as a whole for {} s, every layer looked at once per pass. Unset it.",
            smix_driver::chain::usual().as_secs()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_variable_is_said_whatever_it_holds_and_an_unset_one_is_not() {
        let mut said = 0;
        for value in ["9000", ""] {
            let n = notice(Some(OsStr::new(value))).expect("set is set");
            assert!(n.contains(TAP_OCR_POLL_MS), "{n}");
            assert!(n.contains("no longer has any effect"), "{n}");
            said += 1;
        }
        assert_eq!(said, 2);
        assert_eq!(notice(None), None);
    }

    /// The sentence says whole seconds.
    #[test]
    fn the_seconds_said_are_the_whole_bound() {
        let usual = smix_driver::chain::usual();
        assert_eq!(std::time::Duration::from_secs(usual.as_secs()), usual);
        let n = notice(Some(OsStr::new("1"))).expect("set");
        assert!(n.contains(&format!("for {} s,", usual.as_secs())), "{n}");
    }
}

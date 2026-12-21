//! Whether what a command changed was read back as asked.

use serde::ser::SerializeMap;
use smix_driver::looked::{Differs, NotRead, Unverified};
use smix_error::Cause;
use smix_runner_wire::{LAST_READS, READ, READ_OUTCOME, ReadOutcome, ReadValue};

/// The key of the switch that accepted a reading that differs.
pub(super) const ALLOWED_BY: &str = "allowedBy";

/// What a verified result is built from. Only this file makes one, and it
/// makes one only when handed a value that was read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen(());

/// Whether what the command changed was read back and is what was asked
/// for; when not, why it could not be read or what was read instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verified {
    Matched(Seen),
    Unread(NotRead),
    Differs(Differs),
}

impl Verified {
    /// Read back, and as asked. It is handed the value the command read
    /// after its change and found to be what was asked for: a state word,
    /// a list the app is gone from, a hit check's verdict. Holding it
    /// against what was asked is the caller's, since no one comparison
    /// fits them all; what this takes away is saying yes with nothing read
    /// in hand.
    pub(crate) fn read_as_asked<T: ?Sized>(_read: &T) -> Self {
        Self::Matched(Seen(()))
    }

    pub(crate) fn unread(why: impl Into<String>) -> Self {
        Unverified::unread(why).into()
    }

    pub(crate) fn differs(whose: Cause, read: ReadValue, words: impl Into<String>) -> Self {
        Unverified::differs(whose, read, words).into()
    }

    pub(crate) fn read_outcome(&self) -> ReadOutcome {
        match self {
            Self::Matched(_) => ReadOutcome::Matched,
            Self::Unread(_) => ReadOutcome::Unread,
            Self::Differs(_) => ReadOutcome::Differs,
        }
    }

    pub(crate) fn why(&self) -> Option<&str> {
        match self {
            Self::Matched(_) => None,
            Self::Unread(unread) => Some(unread.why()),
            Self::Differs(differs) => Some(differs.words()),
        }
    }

    /// Whether the result fails its command: a reading that differs and no
    /// switch accepted.
    pub(crate) fn fails(&self) -> bool {
        match self {
            Self::Matched(_) | Self::Unread(_) => false,
            Self::Differs(differs) => differs.allowed_by().is_none(),
        }
    }

    /// Whose failure a reading that differs is.
    pub(crate) fn whose(&self) -> Option<Cause> {
        match self {
            Self::Matched(_) | Self::Unread(_) => None,
            Self::Differs(differs) => Some(differs.whose()),
        }
    }

    /// The value a reading that differs read, failing or accepted.
    pub(crate) fn read(&self) -> Option<&ReadValue> {
        match self {
            Self::Matched(_) | Self::Unread(_) => None,
            Self::Differs(differs) => Some(differs.read()),
        }
    }

    /// The switch that accepted a reading that differs.
    pub(crate) fn allowed_by(&self) -> Option<&'static str> {
        match self {
            Self::Matched(_) | Self::Unread(_) => None,
            Self::Differs(differs) => differs.allowed_by(),
        }
    }

    pub(crate) fn last_reads(&self) -> Option<&[ReadValue; 2]> {
        match self {
            Self::Matched(_) | Self::Differs(_) => None,
            Self::Unread(unread) => unread.last_reads(),
        }
    }

    /// Write `why`, `readOutcome` and, when there, `lastReads`, `read` and
    /// `allowedBy`: the one writer of these keys for a result and a failure.
    pub(crate) fn write<M: SerializeMap>(&self, to: &mut M) -> Result<(), M::Error> {
        to.serialize_entry("why", &self.why())?;
        to.serialize_entry(READ_OUTCOME, &self.read_outcome())?;
        if let Some(reads) = self.last_reads() {
            to.serialize_entry(LAST_READS, reads)?;
        }
        if let Some(read) = self.read() {
            to.serialize_entry(READ, read)?;
        }
        if let Some(switch) = self.allowed_by() {
            to.serialize_entry(ALLOWED_BY, switch)?;
        }
        Ok(())
    }

    /// What was read as asked, or why it could not be verified.
    pub(crate) fn split(self) -> Result<Seen, Unverified> {
        match self {
            Self::Matched(seen) => Ok(seen),
            Self::Unread(unread) => Err(Unverified::Unread(unread)),
            Self::Differs(differs) => Err(Unverified::Differs(differs)),
        }
    }

    pub(crate) fn reworded(self, f: impl FnOnce(String) -> String) -> Self {
        match self {
            Self::Matched(seen) => seen.into(),
            Self::Unread(unread) => Unverified::Unread(unread).reworded(f).into(),
            Self::Differs(differs) => Unverified::Differs(differs).reworded(f).into(),
        }
    }

    /// A verified result for a test to hold a verdict against.
    #[cfg(test)]
    pub(crate) fn read_in_a_test() -> Self {
        Self::read_as_asked("a test's own value")
    }
}

impl From<Unverified> for Verified {
    fn from(unverified: Unverified) -> Self {
        match unverified {
            Unverified::Unread(unread) => Self::Unread(unread),
            Unverified::Differs(differs) => Self::Differs(differs),
        }
    }
}

impl From<Seen> for Verified {
    fn from(seen: Seen) -> Self {
        Self::Matched(seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_verdicts_report_their_outcome_and_words() {
        let matched = Verified::read_in_a_test();
        assert_eq!(matched.read_outcome(), ReadOutcome::Matched);
        assert_eq!(matched.why(), None);

        let unread = Verified::unread("could not read");
        assert_eq!(unread.read_outcome(), ReadOutcome::Unread);
        assert_eq!(unread.why(), Some("could not read"));

        let differs = Verified::differs(Cause::Device, ReadValue::flag(true), "still on");
        assert_eq!(differs.read_outcome(), ReadOutcome::Differs);
        assert_eq!(differs.why(), Some("still on"));
    }

    #[test]
    fn only_a_difference_no_switch_accepted_fails() {
        let read = ReadValue::flag(true);
        let differs = Verified::differs(Cause::App, read.clone(), "x");
        assert!(differs.fails());
        assert_eq!(differs.whose(), Some(Cause::App));
        assert_eq!(differs.read(), Some(&read));
        assert_eq!(differs.allowed_by(), None);
        let allowed = Verified::from(Unverified::differs_allowed_by(
            "S=warn",
            Cause::App,
            read.clone(),
            "x",
        ));
        assert!(!allowed.fails());
        assert_eq!(allowed.read(), Some(&read));
        assert_eq!(allowed.allowed_by(), Some("S=warn"));
        for other in [Verified::read_in_a_test(), Verified::unread("x")] {
            assert!(!other.fails());
            assert_eq!(
                (other.whose(), other.read(), other.allowed_by()),
                (None, None, None)
            );
        }
    }

    #[test]
    fn splitting_keeps_each_read_and_its_verdict() {
        let matched = Verified::read_in_a_test();
        assert_eq!(matched.clone().split().map(Verified::from), Ok(matched));

        let unread = Unverified::unread("could not read");
        let verified = Verified::from(unread.clone());
        assert!(matches!(verified, Verified::Unread(_)));
        assert_eq!(verified.split(), Err(unread));

        let read = ReadValue::flag(true);
        let differs = Unverified::differs(Cause::Device, read.clone(), "still on");
        let verified = Verified::from(differs);
        assert!(matches!(verified, Verified::Differs(_)));
        let kept = verified.split().expect_err("read differs");
        assert_eq!(kept.whose(), Some(Cause::Device));
        assert_eq!(kept.why(), "still on");
        assert_eq!(kept.read(), Some(&read));
    }

    #[test]
    fn splitting_a_still_changing_read_keeps_both_values() {
        let older = ReadValue::word("on");
        let newer = ReadValue::word("off");
        let verified = Verified::from(Unverified::still_changing(
            "changing",
            older.clone(),
            newer.clone(),
        ));
        assert!(matches!(verified, Verified::Unread(_)));
        let kept = verified.split().expect_err("still changing");
        assert_eq!(kept.why(), "changing");
        assert_eq!(kept.last_reads(), Some(&[older, newer]));
    }
}

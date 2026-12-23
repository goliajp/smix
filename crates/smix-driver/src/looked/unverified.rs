use super::Ended;
use smix_error::Cause;
use smix_runner_wire::{ReadOutcome, ReadValue};

/// What was read where something else was asked for: the value and the words that say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differs {
    whose: Cause,
    read: ReadValue,
    words: String,
    allowed_by: Option<&'static str>,
}

impl Differs {
    /// Whose failure it is when it fails.
    pub fn whose(&self) -> Cause {
        self.whose
    }

    /// The value read (JSON `read`).
    pub fn read(&self) -> &ReadValue {
        &self.read
    }

    /// What was read, in words (JSON `why`).
    pub fn words(&self) -> &str {
        &self.words
    }

    /// The switch that accepted it.
    pub fn allowed_by(&self) -> Option<&'static str> {
        self.allowed_by
    }
}

/// Why nothing judgeable was read, and the last two reads when the value was still changing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRead {
    why: String,
    last_reads: Option<[ReadValue; 2]>,
}

impl NotRead {
    /// Why nothing judgeable was read.
    pub fn why(&self) -> &str {
        &self.why
    }

    /// The last two reads when still changing, older first.
    pub fn last_reads(&self) -> Option<&[ReadValue; 2]> {
        self.last_reads.as_ref()
    }
}

/// What the last two looks of a looking that reached its bound read, where
/// neither read what was asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum AtDeadline<'a, T> {
    /// Both read the same.
    Same,
    /// The look before the last read this, and the last something else.
    Changed(&'a T),
    /// No read before the last is known: there was one look, the look before
    /// read no value, or whoever looked did not say what it read.
    OneLook,
}

// derived, both would ask the same of `T`, which is only borrowed here
impl<T> Copy for AtDeadline<'_, T> {}

impl<T> Clone for AtDeadline<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Why a change is not verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unverified {
    /// Nothing judgeable was read.
    Unread(NotRead),
    /// The reading differs from what was asked for.
    Differs(Differs),
}

impl Unverified {
    /// No value was read: why.
    pub fn unread(why: impl Into<String>) -> Self {
        Self::Unread(NotRead {
            why: why.into(),
            last_reads: None,
        })
    }

    /// The reading was still changing when the bound passed: why, and the last two reads,
    /// older first.
    pub fn still_changing(why: impl Into<String>, older: ReadValue, newer: ReadValue) -> Self {
        Self::Unread(NotRead {
            why: why.into(),
            last_reads: Some([older, newer]),
        })
    }

    /// A judgeable reading that differs from what was asked: whose failure that is, the value
    /// read, and the sentence that says it.
    pub fn differs(whose: Cause, read: ReadValue, words: impl Into<String>) -> Self {
        Self::differing(None, whose, read, words.into())
    }

    /// A differing read accepted through `switch`, an environment variable and its value.
    pub fn differs_allowed_by(
        switch: &'static str,
        whose: Cause,
        read: ReadValue,
        words: impl Into<String>,
    ) -> Self {
        Self::differing(Some(switch), whose, read, words.into())
    }

    fn differing(
        allowed_by: Option<&'static str>,
        whose: Cause,
        read: ReadValue,
        words: String,
    ) -> Self {
        Self::Differs(Differs {
            whose,
            read,
            words,
            allowed_by,
        })
    }

    /// What a looking that reached its bound came to, from its last look and the one before it,
    /// neither of which read what was asked for. The same at both differs; two things are a
    /// reading still changing, with both values; a last look with no read before it is not judged.
    pub fn at_the_deadline<T>(
        (last, previous): (&T, Option<&T>),
        whose: Cause,
        value_of: impl Fn(&T) -> ReadValue,
        words: impl Fn(AtDeadline<'_, T>) -> String,
        same: impl Fn(&T, &T) -> bool,
    ) -> Self {
        match previous {
            Some(older) if same(older, last) => {
                Self::differs(whose, value_of(last), words(AtDeadline::Same))
            }
            Some(older) => Self::still_changing(
                words(AtDeadline::Changed(older)),
                value_of(older),
                value_of(last),
            ),
            None => Self::unread(format!(
                "{} (no read before the last is known, so whether it still changes is not known)",
                words(AtDeadline::OneLook)
            )),
        }
    }

    /// The ending's outcome with the words from [`super::as_it_ended`]. Settled and answered
    /// reads differ and carry the last value; at the bound [`Self::at_the_deadline`] judges.
    pub fn as_it_ended<T>(
        (ended, (last, previous)): (Ended, (&T, Option<&T>)),
        whose: Cause,
        value_of: impl Fn(&T) -> ReadValue,
        words: impl Fn(AtDeadline<'_, T>) -> String,
        same: impl Fn(&T, &T) -> bool,
    ) -> Self {
        let said = |at: AtDeadline<'_, T>| super::as_it_ended(ended, words(at));
        match ended {
            Ended::Settled | Ended::Answered => {
                Self::differs(whose, value_of(last), said(AtDeadline::Same))
            }
            Ended::Bound => Self::at_the_deadline((last, previous), whose, value_of, said, same),
        }
    }

    /// Whether a judgeable reading differed or was unavailable.
    pub fn read_outcome(&self) -> ReadOutcome {
        match self {
            Self::Unread(_) => ReadOutcome::Unread,
            Self::Differs(_) => ReadOutcome::Differs,
        }
    }

    /// Why nothing judgeable was read, or what was read in words.
    pub fn why(&self) -> &str {
        match self {
            Self::Unread(unread) => unread.why(),
            Self::Differs(differs) => differs.words(),
        }
    }

    /// The differing reading, its whose, value and words together.
    pub fn as_differs(&self) -> Option<&Differs> {
        match self {
            Self::Unread(_) => None,
            Self::Differs(differs) => Some(differs),
        }
    }

    /// Whose failure it is, present when the reading differs.
    pub fn whose(&self) -> Option<Cause> {
        match self {
            Self::Unread(_) => None,
            Self::Differs(differs) => Some(differs.whose()),
        }
    }

    /// The value read, present when the reading differs.
    pub fn read(&self) -> Option<&ReadValue> {
        match self {
            Self::Unread(_) => None,
            Self::Differs(differs) => Some(differs.read()),
        }
    }

    /// The last two reads from [`Self::still_changing`], older first.
    pub fn last_reads(&self) -> Option<&[ReadValue; 2]> {
        match self {
            Self::Unread(unread) => unread.last_reads(),
            Self::Differs(_) => None,
        }
    }

    /// The switch that accepted a differing read from [`Self::differs_allowed_by`].
    pub fn allowed_by(&self) -> Option<&'static str> {
        match self {
            Self::Unread(_) => None,
            Self::Differs(differs) => differs.allowed_by(),
        }
    }

    /// The reading that differed, or this when nothing judgeable was read.
    pub fn into_differs(self) -> Result<Differs, Self> {
        match self {
            Self::Differs(differs) => Ok(differs),
            unread @ Self::Unread(_) => Err(unread),
        }
    }

    /// The same outcome and readings with its words passed through `f`.
    pub fn reworded(self, f: impl FnOnce(String) -> String) -> Self {
        match self {
            Self::Unread(mut unread) => {
                unread.why = f(unread.why);
                Self::Unread(unread)
            }
            Self::Differs(mut differs) => {
                differs.words = f(differs.words);
                Self::Differs(differs)
            }
        }
    }
}

impl From<Differs> for Unverified {
    fn from(differs: Differs) -> Self {
        Self::Differs(differs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONCE: &str =
        "(no read before the last is known, so whether it still changes is not known)";

    fn said(at: AtDeadline<'_, &str>) -> String {
        match at {
            AtDeadline::Same => "same".into(),
            AtDeadline::Changed(older) => format!("{older} before"),
            AtDeadline::OneLook => "one look".into(),
        }
    }

    fn word(read: &&str) -> ReadValue {
        ReadValue::word(*read)
    }

    #[test]
    fn the_last_two_looks_decide_what_a_deadline_came_to() {
        let at = |previous| {
            Unverified::at_the_deadline((&"b", previous), Cause::Device, word, said, |a, b| a == b)
        };
        assert_eq!(
            at(Some(&"b")),
            Unverified::differs(Cause::Device, ReadValue::word("b"), "same")
        );
        assert_eq!(
            at(Some(&"a")),
            Unverified::still_changing("a before", ReadValue::word("a"), ReadValue::word("b"))
        );
        assert_eq!(at(None), Unverified::unread(format!("one look {ONCE}")));
    }

    #[test]
    fn the_ending_classifies_the_read_and_keeps_the_existing_words() {
        let as_it_ended = |ended, previous| {
            let looks = (&"on", previous);
            Unverified::as_it_ended((ended, looks), Cause::Device, word, said, |a, b| a == b)
        };
        for (ended, previous, outcome, words) in [
            (Ended::Settled, Some(&"on"), ReadOutcome::Differs, "same"),
            (Ended::Answered, None, ReadOutcome::Differs, "same"),
            (Ended::Bound, Some(&"on"), ReadOutcome::Differs, "same"),
            (
                Ended::Bound,
                Some(&"off"),
                ReadOutcome::Unread,
                "off before",
            ),
            (Ended::Bound, None, ReadOutcome::Unread, "one look"),
        ] {
            let read = as_it_ended(ended, previous);
            assert_eq!(read.read_outcome(), outcome, "{ended:?} {previous:?}");
            let ended_so = super::super::as_it_ended(ended, words);
            let once = read.last_reads().is_none() && outcome == ReadOutcome::Unread;
            let said = if once {
                format!("{ended_so} {ONCE}")
            } else {
                ended_so
            };
            assert_eq!(read.why(), said);
            let value = (outcome == ReadOutcome::Differs).then(|| ReadValue::word("on"));
            assert_eq!(read.read(), value.as_ref(), "{ended:?} {previous:?}");
        }
    }

    #[test]
    fn each_unverified_read_keeps_its_own_words_and_evidence() {
        let value = ReadValue::word("on");
        let readings = [ReadValue::word("a"), ReadValue::word("b")];
        let differs = Unverified::differs(Cause::Device, value.clone(), "x");
        assert_eq!(differs.whose(), Some(Cause::Device));
        assert_eq!(differs.allowed_by(), None);
        assert_eq!(differs.read(), Some(&value));
        assert_eq!(differs.last_reads(), None);
        assert_eq!(differs.why(), "x");

        let allowed = Unverified::differs_allowed_by("S=warn", Cause::App, value.clone(), "x");
        assert_eq!(allowed.whose(), Some(Cause::App));
        assert_eq!(allowed.allowed_by(), Some("S=warn"));
        assert_eq!(allowed.read(), Some(&value));
        assert_eq!(allowed.last_reads(), None);
        assert_eq!(allowed.why(), "x");

        let unread = Unverified::unread("x");
        assert_eq!(unread.whose(), None);
        assert_eq!(unread.allowed_by(), None);
        assert_eq!(unread.read(), None);
        assert_eq!(unread.last_reads(), None);
        assert_eq!(unread.why(), "x");

        let changing = Unverified::still_changing("x", readings[0].clone(), readings[1].clone());
        assert_eq!(changing.whose(), None);
        assert_eq!(changing.allowed_by(), None);
        assert_eq!(changing.read(), None);
        assert_eq!(changing.last_reads(), Some(&readings));
        assert_eq!(changing.why(), "x");
    }

    #[test]
    fn rewording_preserves_the_read_values() {
        let value = ReadValue::word("on");
        let differs = Unverified::differs(Cause::Device, value.clone(), "x");
        let reworded = differs.reworded(|why| format!("read: {why}"));
        assert_eq!(reworded.why(), "read: x");
        assert_eq!(reworded.read(), Some(&value));

        let older = ReadValue::word("a");
        let newer = ReadValue::word("b");
        let changing = Unverified::still_changing("x", older.clone(), newer.clone());
        let reworded = changing.reworded(|why| format!("read: {why}"));
        assert_eq!(reworded.why(), "read: x");
        assert_eq!(reworded.last_reads(), Some(&[older, newer]));
    }
}

//! What the last change an [`App`] method made was read back as.

use smix_driver::looked::Unverified;
use smix_driver::{ClearRead, Cleared, ReadOutcome, ReadValue, TypedRead};
use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use std::sync::Mutex;

use crate::App;

/// What a method that changes something read back of its change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadNote {
    /// The method that made the change.
    pub verb: &'static str,
    /// Whether the change read back as asked, read otherwise, or was not read.
    pub outcome: ReadOutcome,
    /// Why nothing judgeable was read, or what was read in words; `None`
    /// when it read back as asked.
    pub why: Option<String>,
    /// The value read, when it differs from what was asked.
    pub read: Option<ReadValue>,
    /// The last two reads of a value still changing at the bound, older first.
    pub last_reads: Option<[ReadValue; 2]>,
}

impl ReadNote {
    pub(crate) fn of(verb: &'static str, read: &Result<(), Unverified>) -> Self {
        match read {
            Ok(()) => Self {
                verb,
                outcome: ReadOutcome::Matched,
                why: None,
                read: None,
                last_reads: None,
            },
            Err(not) => Self {
                verb,
                outcome: not.read_outcome(),
                why: Some(not.why().to_owned()),
                read: not.read().cloned(),
                last_reads: not.last_reads().cloned(),
            },
        }
    }

    pub(crate) fn of_typed(verb: &'static str, typed: &TypedRead) -> Self {
        Self {
            verb,
            outcome: typed.read_outcome(),
            why: typed.why().map(str::to_owned),
            read: typed.read_value(),
            last_reads: typed.last_reads(),
        }
    }

    fn of_cleared(verb: &'static str, cleared: &Cleared) -> Self {
        let read = match &cleared.after {
            ClearRead::Matched => Ok(()),
            ClearRead::Unread { why, .. } => Err(Unverified::unread(why.clone())),
        };
        Self::of(verb, &read)
    }
}

/// The failure of a change read otherwise, unless a switch accepted it.
fn read_otherwise(verb: &str, not: &Unverified) -> Option<ExpectationFailure> {
    let differs = not.as_differs().filter(|d| d.allowed_by().is_none())?;
    let mut failure = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message: format!("{verb}: {}", differs.words()),
        ..FailureInit::caused_by(differs.whose())
    });
    failure.read = Some(differs.read().clone());
    Some(failure)
}

/// The note of the last method that read back its change.
#[derive(Debug, Default)]
pub(crate) struct LastRead(Mutex<Option<ReadNote>>);

impl LastRead {
    fn put(&self, note: Option<ReadNote>) {
        *self.0.lock().expect("read note mutex poisoned") = note;
    }
}

impl App {
    /// What the last method that changes something and reads it back read
    /// of its change, replaced by the next such method. `None` before one,
    /// and after one that read nothing because it failed before reading.
    ///
    /// A change read otherwise is also that method's `Err`; one that could
    /// not be read leaves the method `Ok` and is said only here.
    pub fn last_read(&self) -> Option<ReadNote> {
        self.last_read
            .0
            .lock()
            .expect("read note mutex poisoned")
            .clone()
    }

    /// Note `read` for `verb`; a change read otherwise fails.
    pub(crate) fn noted(
        &self,
        verb: &'static str,
        read: Result<(), Unverified>,
    ) -> Result<(), ExpectationFailure> {
        let failed = read
            .as_ref()
            .err()
            .and_then(|not| read_otherwise(verb, not));
        self.last_read.put(Some(ReadNote::of(verb, &read)));
        failed.map_or(Ok(()), Err)
    }

    /// Note what a typing into a field read, from its reading or from the
    /// reading its failure carries.
    pub(crate) fn note_typed(
        &self,
        verb: &'static str,
        out: &Result<TypedRead, ExpectationFailure>,
    ) {
        let typed = match out {
            Ok(typed) => Some(typed),
            Err(e) => e.typed.as_ref(),
        };
        self.last_read
            .put(typed.map(|typed| ReadNote::of_typed(verb, typed)));
    }

    /// Note what a clear read of the field.
    pub(crate) fn note_cleared(
        &self,
        verb: &'static str,
        out: &Result<Cleared, ExpectationFailure>,
    ) {
        self.last_read.put(match out {
            Ok(cleared) => Some(ReadNote::of_cleared(verb, cleared)),
            Err(e) => e.typed.as_ref().map(|t| ReadNote::of_typed(verb, t)),
        });
    }

    /// No note: a method that reads back starts here, so one that fails
    /// before it reads leaves none.
    pub(crate) fn unnoted(&self) {
        self.last_read.put(None);
    }

    /// Note what a touch read of where it landed: its verdict, or the miss
    /// its failure carries; nothing for any other failure.
    pub(crate) fn note_touch(
        &self,
        verb: &'static str,
        out: Result<&smix_driver::ActVerdict, &ExpectationFailure>,
    ) {
        self.last_read.put(match out {
            Ok(verdict) => Some(ReadNote::of(verb, &verdict.read_back())),
            // the verdict the failure was made from
            Err(e) if e.code == FailureCode::TapMissed => {
                let missed = smix_driver::ActVerdict::Missed(e.message.clone());
                Some(ReadNote::of(verb, &missed.read_back()))
            }
            Err(_) => None,
        });
    }
}

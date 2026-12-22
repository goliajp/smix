//! What typing into a field read back, as every surface says it.

use serde::{Deserialize, Serialize};

use crate::{ReadOutcome, ReadValue};

mod cleared_by;
mod focus;
mod getters;
mod held;
mod sentence;

pub use cleared_by::ClearedBy;
pub use focus::{
    ClearRead, Cleared, FocusJudged, FocusNotJudged, FocusRefusal, FocusedSaid, IdentifiedBy,
    TappedSaid, TypedAsk, focus_judged_of,
};
pub use held::{CUT_BACK_OFF, Held, READ_TEXT_SHOWN, Tapped, cut_for_showing, words_of};

/// What typing into a field read back. Fields are private to this file; built only by the constructors below.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedRead {
    read_outcome: ReadOutcome,
    before: Option<Held>,
    after: Option<Held>,
    typed_chars: usize,
    with_reads: bool,
    secret: bool,
    identified_by: Option<IdentifiedBy>,
    why: Option<String>,
    /// the runner's word
    #[serde(skip_serializing_if = "Option::is_none")]
    unread_because: Option<String>,
    /// field_not_empty only
    #[serde(skip_serializing_if = "Option::is_none")]
    remains: Option<Held>,
    /// the read before `after`, still_changing only
    #[serde(skip)]
    previous: Option<Held>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_judged: Option<FocusJudged>,
    /// a warning of the caller's own, said after the reading's
    #[serde(skip)]
    warning_beside: Option<String>,
    #[serde(skip)]
    focus_not_judged: Option<FocusNotJudged>,
    #[serde(skip)]
    selector_said: Option<String>,
    /// the reading's own reason, before any focus sentence
    #[serde(skip)]
    reason: Option<String>,
    #[serde(skip)]
    clears: Option<u32>,
    #[serde(skip)]
    older_runner: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cleared_by: Option<ClearedBy>,
    /// keys followed the clear
    #[serde(skip)]
    keys_after_clear: bool,
}

/// The facts of a reading that every constructor takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypedFacts {
    /// What the field held before the keys.
    pub before: Option<Held>,
    /// What it holds now.
    pub after: Option<Held>,
    /// How many characters were to be read.
    pub typed_chars: usize,
    /// The caller said what the field will read.
    pub with_reads: bool,
    /// The text is a declared secret.
    pub secret: bool,
    /// How the runner found the field.
    pub identified_by: Option<IdentifiedBy>,
}

const STILL_CHANGING: &str = "still_changing";
/// Why a reading is unread when the keys went out and the focus was not seen in what was tapped.
pub const FOCUS_NOT_JUDGED: &str = "focus_not_judged";
const OLDER_WHY: &str = "the runner did not say what the field read: it is older than this smix";

/// What a reading says beside an older runner's answer.
fn older_warning() -> String {
    format!(
        "the runner on this port is older than this smix and reads no field back: replace it \
         with {}",
        crate::bring_up::REPLACE_RUNNER
    )
}

impl TypedRead {
    fn blank(outcome: ReadOutcome) -> Self {
        TypedRead {
            read_outcome: outcome,
            before: None,
            after: None,
            typed_chars: 0,
            with_reads: false,
            secret: false,
            identified_by: None,
            why: None,
            unread_because: None,
            remains: None,
            previous: None,
            warning: None,
            focus_judged: None,
            warning_beside: None,
            focus_not_judged: None,
            selector_said: None,
            reason: None,
            clears: None,
            older_runner: false,
            cleared_by: None,
            keys_after_clear: false,
        }
    }

    fn of(outcome: ReadOutcome, facts: TypedFacts) -> Self {
        TypedRead {
            read_outcome: outcome,
            before: facts.before,
            after: facts.after,
            typed_chars: facts.typed_chars,
            with_reads: facts.with_reads,
            secret: facts.secret,
            identified_by: facts.identified_by,
            ..Self::blank(outcome)
        }
    }

    /// Read as asked, at two reads in a row.
    pub fn matched(facts: TypedFacts) -> Self {
        Self::of(ReadOutcome::Matched, facts).settled()
    }

    /// Read a value other than asked, at two reads in a row.
    pub fn differs(facts: TypedFacts) -> Self {
        Self::of(ReadOutcome::Differs, facts).settled()
    }

    /// Nothing read at all.
    pub fn unread(why: impl Into<String>) -> Self {
        TypedRead {
            reason: Some(why.into()),
            ..Self::blank(ReadOutcome::Unread)
        }
        .settled()
    }

    /// Unread, for the runner's word `because`.
    pub fn unread_for(facts: TypedFacts, because: &str, why: String) -> Self {
        TypedRead {
            unread_because: Some(because.to_string()),
            reason: Some(why),
            ..Self::of(ReadOutcome::Unread, facts)
        }
        .settled()
    }

    /// Unread; builds its own `why` from the last two reads.
    pub fn still_changing(facts: TypedFacts, previous: Held) -> Self {
        TypedRead {
            unread_because: Some(STILL_CHANGING.to_string()),
            previous: Some(previous),
            ..Self::of(ReadOutcome::Unread, facts)
        }
        .settled()
    }

    /// Unread; nothing was typed because the field was not shown empty.
    pub fn not_empty(facts: TypedFacts, remains: Option<Held>, clears: u32) -> Self {
        TypedRead {
            remains,
            clears: Some(clears),
            ..Self::of(ReadOutcome::Unread, facts)
        }
        .settled()
    }

    /// Unread; nothing was typed, and the clear before the refusal had already run.
    pub fn refused_after_clear(
        before: Option<Held>,
        clears: u32,
        secret: bool,
        why: String,
    ) -> Self {
        TypedRead {
            before,
            secret,
            clears: Some(clears),
            reason: Some(why),
            ..Self::blank(ReadOutcome::Unread)
        }
        .settled()
    }

    /// Unread, with a warning that the runner predates the read.
    pub fn older_runner() -> Self {
        TypedRead {
            reason: Some(OLDER_WHY.to_string()),
            older_runner: true,
            ..Self::blank(ReadOutcome::Unread)
        }
        .settled()
    }

    /// The same reading, read by another means (the focus-moved read by selector).
    pub fn matched_by(self, by: IdentifiedBy, after: Held) -> Self {
        TypedRead {
            read_outcome: ReadOutcome::Matched,
            identified_by: Some(by),
            after: Some(after),
            unread_because: None,
            previous: None,
            reason: None,
            ..self
        }
        .settled()
    }

    /// `why` and `warning` follow from the fields, here and nowhere else.
    fn settled(mut self) -> Self {
        let focus = self.focus_sentence();
        self.why = match self.read_outcome {
            ReadOutcome::Matched => None,
            ReadOutcome::Differs => Some(self.differs_said()),
            ReadOutcome::Unread => {
                let own = self.own_reason();
                Some(match focus.as_deref() {
                    Some(f) => format!("{f}; {own}"),
                    None => own,
                })
            }
        };
        let own = if self.older_runner {
            Some(older_warning())
        } else {
            match self.read_outcome {
                ReadOutcome::Matched => focus,
                ReadOutcome::Unread if self.unread_because.as_deref() == Some(FOCUS_NOT_JUDGED) => {
                    self.why.clone()
                }
                ReadOutcome::Unread | ReadOutcome::Differs => None,
            }
        };
        self.warning = match (own, self.warning_beside.clone()) {
            (Some(own), Some(beside)) => Some(format!("{own}; {beside}")),
            (own, beside) => own.or(beside),
        };
        self
    }

    /// This reading with every `text` removed (lengths stay).
    pub fn without_text(self) -> Self {
        let strip = |h: Option<Held>| h.map(Held::without_text);
        TypedRead {
            before: strip(self.before),
            after: strip(self.after),
            remains: strip(self.remains),
            previous: strip(self.previous),
            secret: true,
            ..self
        }
        .settled()
    }

    /// This reading with `mask` put on every sentence it says: `why`,
    /// `warning` and what they are built from, which name the selector and
    /// can name the element that held the focus.
    #[must_use]
    pub fn with_words_masked(self, mask: impl Fn(&str) -> String) -> Self {
        let words = |said: Option<String>| said.map(|s| mask(&s));
        TypedRead {
            why: words(self.why),
            warning: words(self.warning),
            warning_beside: words(self.warning_beside),
            selector_said: words(self.selector_said),
            reason: words(self.reason),
            ..self
        }
    }

    /// `read` of a result: `Some` for a `differs` (what the field read) and for `not_empty` (what remains).
    pub fn read_value(&self) -> Option<ReadValue> {
        match self.read_outcome {
            ReadOutcome::Differs => self.after.as_ref().map(Held::read_value),
            ReadOutcome::Unread if self.clears.is_some() => {
                self.remains.as_ref().map(Held::read_value)
            }
            ReadOutcome::Unread | ReadOutcome::Matched => None,
        }
    }

    /// `lastReads` of a result: `Some([older, newer])` only for `still_changing`.
    pub fn last_reads(&self) -> Option<[ReadValue; 2]> {
        if self.unread_because.as_deref() != Some(STILL_CHANGING) {
            return None;
        }
        Some([
            self.previous.as_ref()?.read_value(),
            self.after.as_ref()?.read_value(),
        ])
    }

    /// This reading, of a fill whose focus was not judged: an unread's `why` becomes
    /// `<focus sentence>; <why>`; a matched's `warning` becomes the focus sentence; a differs
    /// keeps its fields and `sentence(verb)` ends with ` [<focus sentence>]`.
    /// `selector_said` is `describe_selector` of what the caller wrote.
    pub fn with_focus_not_judged(self, why: FocusNotJudged, selector_said: &str) -> Self {
        TypedRead {
            focus_not_judged: Some(why),
            selector_said: Some(selector_said.to_string()),
            ..self
        }
        .settled()
    }

    /// This reading with `said` after what its own `warning` says.
    #[must_use]
    pub fn with_warning_beside(self, said: String) -> Self {
        TypedRead {
            warning_beside: Some(said),
            ..self
        }
        .settled()
    }

    /// `focusJudged` of a result.
    pub fn with_focus_judged(self, judged: FocusJudged) -> Self {
        TypedRead {
            focus_judged: Some(judged),
            ..self
        }
    }
}

#[cfg(test)]
#[path = "typed/tests.rs"]
mod tests;

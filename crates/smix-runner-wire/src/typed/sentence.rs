//! The sentences a reading is said in, built from its fields and never
//! copied from a runner.

use super::{FocusNotJudged, Held, STILL_CHANGING, TypedRead};
use crate::ReadOutcome;

/// `"<text>" (<n> characters)`, or for a cut text the cut's own count only,
/// or `<n> characters` when the text may not be said.
fn quoted(held: &Held) -> String {
    match (held.shown_text(), held.total) {
        (Some(text), Some(_)) => format!("\"{text}\""),
        (Some(text), None) => format!("\"{text}\" ({} characters)", held.chars),
        (None, _) => format!("{} characters", held.chars),
    }
}

fn read_as(held: &Held) -> String {
    match held.shown_text() {
        Some(text) => format!("\"{text}\""),
        None => format!("{} characters", held.chars),
    }
}

impl TypedRead {
    /// The failure sentence of a reading, built from the fields only.
    pub fn sentence(&self, verb: &str) -> String {
        let body = match self.read_outcome {
            ReadOutcome::Differs => self.differs_words(),
            ReadOutcome::Matched | ReadOutcome::Unread => self.own_reason(),
        };
        let mut out = format!("{verb}: {body}");
        if self.read_outcome == ReadOutcome::Differs
            && let Some(focus) = self.focus_sentence()
        {
            out.push_str(&format!(" [{focus}]"));
        }
        out
    }

    pub(super) fn differs_words(&self) -> String {
        let m = self.typed_chars;
        let Some(after) = self.after.as_ref() else {
            return format!("the field differs from the {m} characters typed");
        };
        let n = after.chars;
        if after.masked {
            let were = if self.with_reads {
                "were to be read"
            } else {
                "were typed"
            };
            return format!(
                "the masked field reads {n} characters where {m} {were}: it differs from the input"
            );
        }
        if after.text.is_none() {
            let typed = if self.with_reads {
                "it was to read"
            } else {
                "typed"
            };
            return format!(
                "the field reads {n} characters, not the {m} {typed}, at two reads in a row"
            );
        }
        let typed = if self.with_reads {
            "characters it was to read"
        } else {
            "characters typed"
        };
        format!(
            "the field reads {}, not the {m} {typed}, at two reads in a row",
            quoted(after)
        )
    }

    /// The reading's own reason, without the focus sentence.
    pub(super) fn own_reason(&self) -> String {
        if let Some(clears) = self.clears
            && self.reason.is_none()
        {
            return match self.remains.as_ref() {
                Some(remains) => format!(
                    "the field still held {} 2 s after it was cleared {clears} times; nothing was typed",
                    quoted(remains)
                ),
                None => format!(
                    "the field held {} characters and could not be read after it was cleared {clears} times; \
                     nothing was typed",
                    self.before.as_ref().map_or(0, |b| b.chars)
                ),
            };
        }
        if self.unread_because.as_deref() == Some(STILL_CHANGING)
            && let (Some(a), Some(b)) = (self.previous.as_ref(), self.after.as_ref())
        {
            return format!(
                "the field still changed after 3 s: it read {} and then {}",
                read_as(a),
                read_as(b)
            );
        }
        self.reason.clone().unwrap_or_default()
    }

    /// The focus sentence for this reading, when its focus was not judged.
    pub fn focus_sentence(&self) -> Option<String> {
        let said = self.selector_said.as_deref().unwrap_or("what was tapped");
        Some(match self.focus_not_judged? {
            FocusNotJudged::NoFocusSeen => format!(
                "no element held the keyboard focus when the runner looked after the tap, so it was not \
                 checked that the focus was in {said}"
            ),
            FocusNotJudged::TappedNotSeen => format!(
                "what the tap matched was not in the runner's view of the screen after the tap, so it was \
                 not checked that the focus was in {said}"
            ),
            FocusNotJudged::NothingToNameIt => format!(
                "{said} matched an element with no identifier, no label and no words of its own to find it \
                 by, so it was not checked that the keyboard focus was in it"
            ),
            FocusNotJudged::NotFoundAgain => format!(
                "{said} was not found again in the tree read after it was aimed at, so it was not checked \
                 that the keyboard focus was in it"
            ),
            FocusNotJudged::Elsewhere => format!(
                "another element held the keyboard focus when the runner looked after the tap, so the \
                 focus was not seen in {said}"
            ),
            FocusNotJudged::NoPositiveWord => format!(
                "the runner did not say that the keyboard focus was in {said}, so it was not checked"
            ),
        })
    }
}

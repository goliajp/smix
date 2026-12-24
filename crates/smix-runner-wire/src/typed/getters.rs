//! One getter per field of a reading.

use std::fmt;

use super::{FocusJudged, FocusNotJudged, Held, IdentifiedBy, TypedRead};
use crate::ReadOutcome;

/// `why`, `reason` and `warning` can quote what the field read: only that there
/// is one is said.
impl fmt::Debug for TypedRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let TypedRead {
            read_outcome,
            before,
            after,
            typed_chars,
            with_reads,
            secret,
            identified_by,
            why,
            unread_because,
            remains,
            previous,
            warning,
            focus_judged,
            warning_beside,
            focus_not_judged,
            selector_said,
            reason,
            clears,
            older_runner,
            cleared_by,
            keys_after_clear,
        } = self;
        f.debug_struct("TypedRead")
            .field("read_outcome", read_outcome)
            .field("before", before)
            .field("after", after)
            .field("typed_chars", typed_chars)
            .field("with_reads", with_reads)
            .field("secret", secret)
            .field("identified_by", identified_by)
            .field("why", &why.as_ref().map(|_| format_args!("..")))
            .field("unread_because", unread_because)
            .field("remains", remains)
            .field("previous", previous)
            .field("warning", &warning.as_ref().map(|_| format_args!("..")))
            .field(
                "warning_beside",
                &warning_beside.as_ref().map(|_| format_args!("..")),
            )
            .field("focus_judged", focus_judged)
            .field("focus_not_judged", focus_not_judged)
            .field("selector_said", selector_said)
            .field("reason", &reason.as_ref().map(|_| format_args!("..")))
            .field("clears", clears)
            .field("older_runner", older_runner)
            .field("cleared_by", cleared_by)
            .field("keys_after_clear", keys_after_clear)
            .finish()
    }
}

impl TypedRead {
    /// The outcome.
    pub fn read_outcome(&self) -> ReadOutcome {
        self.read_outcome
    }
    /// What the field held before.
    pub fn before(&self) -> Option<&Held> {
        self.before.as_ref()
    }
    /// What the field holds now.
    pub fn after(&self) -> Option<&Held> {
        self.after.as_ref()
    }
    /// What a clear left.
    pub fn remains(&self) -> Option<&Held> {
        self.remains.as_ref()
    }
    /// The read before `after`.
    pub fn previous(&self) -> Option<&Held> {
        self.previous.as_ref()
    }
    /// Why it is not matched.
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref()
    }
    /// The runner's word for why nothing judgeable was read.
    pub fn unread_because(&self) -> Option<&str> {
        self.unread_because.as_deref()
    }
    /// A warning on a reading that stands.
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }
    /// How the runner found the field.
    pub fn identified_by(&self) -> Option<IdentifiedBy> {
        self.identified_by
    }
    /// How many characters were to be read.
    pub fn typed_chars(&self) -> usize {
        self.typed_chars
    }
    /// The text is a declared secret.
    pub fn secret(&self) -> bool {
        self.secret
    }
    /// How many times a clear ran, for a field it left full or whose fill was refused after it.
    pub fn clears(&self) -> Option<u32> {
        self.clears
    }
    /// Why the focus was not judged.
    pub fn focus_not_judged(&self) -> Option<FocusNotJudged> {
        self.focus_not_judged
    }

    /// `focusJudged` of a result.
    pub fn focus_judged(&self) -> Option<FocusJudged> {
        self.focus_judged
    }
}

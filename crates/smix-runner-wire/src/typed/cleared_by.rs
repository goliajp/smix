use serde::{Deserialize, Serialize};

use super::TypedRead;
use crate::ReadOutcome;

/// How Android emptied a field before the text went in (`clearedBy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClearedBy {
    /// All the text was selected and deleted, by keys.
    SelectDelete,
    /// The field's text was set to nothing.
    SetText,
    /// Delete keys, a bounded number of them.
    KeyEvents,
    /// The field held nothing, and nothing was sent.
    AlreadyEmpty,
}

impl ClearedBy {
    /// The runner's word (`method`). `None` for a word this host does not know.
    pub fn of_wire(word: &str) -> Option<Self> {
        match word {
            "select-delete" => Some(ClearedBy::SelectDelete),
            "set-text" => Some(ClearedBy::SetText),
            "key-events" => Some(ClearedBy::KeyEvents),
            "already-empty" => Some(ClearedBy::AlreadyEmpty),
            _ => None,
        }
    }

    /// The word a result says it in.
    pub fn as_str(self) -> &'static str {
        match self {
            ClearedBy::SelectDelete => "select-delete",
            ClearedBy::SetText => "set-text",
            ClearedBy::KeyEvents => "key-events",
            ClearedBy::AlreadyEmpty => "already-empty",
        }
    }
}

/// What can lose the first keys of a text typed after a set, and what to do.
const KEYS_AFTER_A_SET: &str = "The field was cleared by setting its text; a keyboard that has just \
                                started can refuse the first keys typed after that. Fill it again, \
                                or fill it without reads: the runner then types missing keys again";

impl TypedRead {
    /// `clearedBy` of a result. `typed` says that keys followed the clear,
    /// as they do not for a text set on the field.
    pub fn with_cleared_by(self, by: ClearedBy, typed: bool) -> Self {
        TypedRead {
            cleared_by: Some(by),
            keys_after_clear: typed,
            ..self
        }
        .settled()
    }

    /// `clearedBy` of a result.
    pub fn cleared_by(&self) -> Option<ClearedBy> {
        self.cleared_by
    }

    /// Said beside other text than asked when the clear can have cost the
    /// first keys and nothing typed them again: with `reads` a missing key
    /// cannot be told from one the app rewrote.
    pub(super) fn keys_lost_sentence(&self) -> Option<&'static str> {
        (self.read_outcome == ReadOutcome::Differs
            && self.with_reads
            && self.keys_after_clear
            && self.cleared_by == Some(ClearedBy::SetText))
        .then_some(KEYS_AFTER_A_SET)
    }
}

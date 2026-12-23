use crate::{FocusJudged, Held, ReadOutcome, TypedRead};

/// The reading fields shared by the language bindings.
pub struct BindingTypedRead {
    /// The outcome, in its wire spelling.
    pub read_outcome: String,
    /// Why no judgeable reading was made.
    pub why: Option<String>,
    /// The runner's character count before the call, when read.
    pub before_chars: Option<u32>,
    /// The runner's character count after the call, when read.
    pub after_chars: Option<u32>,
    /// Whether the field masks what it holds, when read.
    pub masked: Option<bool>,
    /// A warning accompanying the reading.
    pub warning: Option<String>,
    /// Where the keyboard focus was judged to be, in its wire spelling.
    pub focus_judged: Option<String>,
    /// How Android emptied the field first, in its wire spelling.
    pub cleared_by: Option<String>,
}

impl From<TypedRead> for BindingTypedRead {
    fn from(read: TypedRead) -> Self {
        let read_outcome = match read.read_outcome() {
            ReadOutcome::Matched => "matched",
            ReadOutcome::Differs => "differs",
            ReadOutcome::Unread => "unread",
        };
        let focus_judged = read.focus_judged().map(|focus| {
            match focus {
                FocusJudged::In => "in",
                FocusJudged::InBox => "inBox",
                FocusJudged::NoFocusSeen => "noFocusSeen",
                FocusJudged::TappedNotSeen => "tappedNotSeen",
                FocusJudged::BoxHoldsNoField => "boxHoldsNoField",
                FocusJudged::Elsewhere => "elsewhere",
                FocusJudged::TappedNotSent => "tappedNotSent",
            }
            .to_string()
        });
        let chars = |held: &Held| u32::try_from(held.chars).ok();
        Self {
            read_outcome: read_outcome.to_string(),
            why: read.why().map(str::to_owned),
            before_chars: read.before().and_then(chars),
            after_chars: read.after().and_then(chars),
            masked: read
                .after()
                .or_else(|| read.before())
                .map(|held| held.masked),
            warning: read.warning().map(str::to_owned),
            focus_judged,
            cleared_by: read.cleared_by().map(|by| by.as_str().to_string()),
        }
    }
}

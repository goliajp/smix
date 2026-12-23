use smix_driver::binding::BindingTypedRead;

/// What the runner could verify after typing.
#[derive(Debug, uniffi::Record)]
pub struct TypedReadFfi {
    /// `matched` when the field read as asked, or `unread` when it could not be judged.
    pub read_outcome: String,
    /// Why the runner could not judge the reading, when unread.
    pub why: Option<String>,
    /// How many characters the field held before the call, in the runner's unit.
    pub before_chars: Option<u32>,
    /// How many characters the field held after the call, in the runner's unit.
    pub after_chars: Option<u32>,
    /// Whether the field masks its contents, if the runner read the field.
    pub masked: Option<bool>,
    /// A warning when the runner was older or could not judge focus.
    pub warning: Option<String>,
    /// The runner's focus judgment.
    pub focus_judged: Option<String>,
    /// How Android emptied the field before the text: `select-delete`, `set-text`, `key-events` or `already-empty`.
    pub cleared_by: Option<String>,
}

impl From<smix_driver::TypedRead> for TypedReadFfi {
    fn from(read: smix_driver::TypedRead) -> Self {
        let read = BindingTypedRead::from(read);
        Self {
            read_outcome: read.read_outcome,
            why: read.why,
            before_chars: read.before_chars,
            after_chars: read.after_chars,
            masked: read.masked,
            warning: read.warning,
            focus_judged: read.focus_judged,
            cleared_by: read.cleared_by,
        }
    }
}

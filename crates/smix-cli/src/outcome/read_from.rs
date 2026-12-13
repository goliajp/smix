//! Where a command that reads back a setting it wrote itself made that
//! read, said in its result as `after.read`.
//!
//! Such a read says the setting holds where it was read and no more: an
//! orientation the runner set and reads back is not the app's layout, a
//! grant in the system's record is not an app that has asked again.

/// The place a read-back of a written setting was made, written beside
/// the command in the table of changes: one word, or the words a command
/// chooses among by the path its read took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadFrom {
    /// The value the runner set, as the same runner reads it back.
    RunnerSetValue,
    /// The system's store of settings the command wrote to.
    SettingsStore,
    /// The system's record of what an app is granted.
    GrantRecord,
    /// adb's list of forwarded ports.
    ForwardList,
    /// The facing devicectl reads of the lit screen of a foldable, which
    /// the runner neither turned nor read.
    DevicectlDisplay,
}

impl ReadFrom {
    /// Every word, in the order declared.
    #[allow(
        dead_code,
        reason = "read by the tests that hold every word to a command that uses it"
    )]
    pub(crate) const ALL: [Self; 5] = [
        Self::RunnerSetValue,
        Self::SettingsStore,
        Self::GrantRecord,
        Self::ForwardList,
        Self::DevicectlDisplay,
    ];

    /// The word `--json` prints.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::RunnerSetValue => "runner-set-value",
            Self::SettingsStore => "settings-store",
            Self::GrantRecord => "grant-record",
            Self::ForwardList => "forward-list",
            Self::DevicectlDisplay => "devicectl-display",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A word added to the enum stops this compiling until it is in `ALL`
    /// at its place.
    #[test]
    fn all_holds_every_word_once_in_order() {
        let place = |from: ReadFrom| match from {
            ReadFrom::RunnerSetValue => 0,
            ReadFrom::SettingsStore => 1,
            ReadFrom::GrantRecord => 2,
            ReadFrom::ForwardList => 3,
            ReadFrom::DevicectlDisplay => 4,
        };
        for (i, from) in ReadFrom::ALL.iter().enumerate() {
            assert_eq!(place(*from), i, "{from:?}");
        }
        assert_eq!(ReadFrom::ALL.len(), 5);
        let words: std::collections::BTreeSet<&str> =
            ReadFrom::ALL.iter().map(|f| f.word()).collect();
        assert_eq!(words.len(), 5, "two words are spelled alike");
    }
}

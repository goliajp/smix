//! Whether what a command changed was read back as asked.

/// What a verified result is built from. Only this file makes one, and it
/// makes one only when handed a value that was read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen(());

/// Whether what the command changed was read back and is what was asked
/// for; when not, why it could not be read or what was read instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verified {
    Yes(Seen),
    No(String),
}

impl Verified {
    /// Read back, and as asked. It is handed the value the command read
    /// after its change and found to be what was asked for: a state word,
    /// a list the app is gone from, a hit check's verdict. Holding it
    /// against what was asked is the caller's, since no one comparison
    /// fits them all; what this takes away is saying yes with nothing read
    /// in hand.
    pub(crate) fn read_as_asked<T: ?Sized>(_read: &T) -> Self {
        Self::Yes(Seen(()))
    }

    /// A verified result for a test to hold a verdict against.
    #[cfg(test)]
    pub(crate) fn read_in_a_test() -> Self {
        Self::read_as_asked("a test's own value")
    }
}

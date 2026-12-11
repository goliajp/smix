use super::*;

/// Whether one action can be carried out on one kind of device.
///
/// Two answers, never three. A cell either works or refuses by name, and
/// "refuses by name" means it can say what it refused, why, and what to
/// do instead — a message with only the first is a dead end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// There is an implementation for this kind of device.
    Works,
    /// There is not, and here is what to say about it.
    RefusedByName {
        /// Why this device cannot do it.
        why: &'static str,
        /// What to do instead. Never empty: `adb-guard` and the
        /// destructive gate both learned that a refusal without a way
        /// out gets worked around rather than read.
        instead: &'static str,
    },
}

/// What one action does on one kind of device, or `None` if the table
/// has never heard of the action.
#[must_use]
pub fn availability(action: &str, kind: DeviceKind) -> Option<Availability> {
    let idx = DeviceKind::ALL.iter().position(|k| *k == kind)?;
    ACTION_PLATFORMS
        .iter()
        .find(|(name, _)| *name == action)
        .map(|(_, row)| row[idx])
}

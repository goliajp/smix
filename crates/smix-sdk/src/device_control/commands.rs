use super::*;

/// What each CLI command that is not a [`DeviceControl`] method does on
/// each kind of device, in [`DeviceKind::ALL`] order, like
/// [`ACTION_PLATFORMS`].
pub const COMMAND_PLATFORMS: &[(&str, [Availability; 4])] = &[];

/// What one such command does on one kind of device, or `None` if the
/// table has no row for it.
#[must_use]
pub fn command_availability(command: &str, kind: DeviceKind) -> Option<Availability> {
    let idx = DeviceKind::ALL.iter().position(|k| *k == kind)?;
    COMMAND_PLATFORMS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, row)| row[idx])
}

#[cfg(test)]
mod tests;

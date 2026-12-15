use std::path::PathBuf;

use smix_simctl::registry::DeviceKind;

/// What this machine's device registry says of a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Registration {
    /// Registered as this kind, and whether it was opted in to having its
    /// own state changed when the registry was read.
    Registered(DeviceKind, bool),
    /// The registry was read and holds no such device.
    NotRegistered,
    /// The registry could not be read, so whether the device is in it is
    /// not known.
    Unreadable {
        /// The registry that could not be read.
        book: PathBuf,
        /// Why.
        why: String,
    },
}

/// What the registry says of `udid`, read by this call.
///
/// The kind decides whether a flow reaches the device through its
/// platform's device tooling or a phone's. The opt-in is what the registry
/// said at this call; a step that needs it reads it again
/// ([`smix_sdk::consent`]).
#[must_use]
pub fn registered_device(udid: &str) -> Registration {
    // the merged view skips a registry that does not open, which would
    // read as one that holds nothing
    if let Some((book, why)) = smix_sdk::consent::unread_book() {
        return Registration::Unreadable { book, why };
    }
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => {
            return Registration::Unreadable {
                book: PathBuf::from("."),
                why: format!("the working directory, where a checkout keeps its registry: {e}"),
            };
        }
    };
    let host = smix_target::Host::open(&cwd);
    match host.registered(udid) {
        Some(row) => Registration::Registered(row.kind, row.destructive_opt_in),
        None => Registration::NotRegistered,
    }
}

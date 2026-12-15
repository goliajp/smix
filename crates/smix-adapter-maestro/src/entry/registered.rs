use std::path::PathBuf;

use smix_sdk::consent::{self, Consent};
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
    let view = host.registry();
    if let Some((book, why)) = view.unread() {
        return Registration::Unreadable {
            book: book.to_path_buf(),
            why: why.to_string(),
        };
    }
    match host.registered(udid) {
        Some(row) => Registration::Registered(
            row.kind,
            row.kind.is_physical() && consent::from_registry(view, udid) == Consent::Given,
        ),
        None => Registration::NotRegistered,
    }
}

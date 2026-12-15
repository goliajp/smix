//! Whether a physical device may be changed in a way its owner would miss:
//! one question, asked where every surface passes, at the time of the action.

use smix_lease::DestructiveRefused;
use smix_simctl::DeviceControlError;
use smix_simctl::registry::{DeviceKind, SimRegistry};

use crate::device_control::{ActionLevel, Availability, DeviceControl, action_level, availability};
use crate::user_state::USER_STATE_ACTIONS;

/// Opening the URL an app wipes its own data on. Not a method of
/// [`DeviceControl`], which only sees a URL being opened.
pub const RESET_APP_DATA: &str = "reset_app_data";

/// What is known about a physical device's opt-in right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consent {
    /// Destructive actions are allowed on it.
    Given,
    /// It is registered and they are not.
    Missing,
    /// Nothing has registered it.
    NotRegistered,
    /// It could not be read, and why.
    Unread(String),
}

/// How a consent is read, given the device as it is addressed. Called for
/// every action that asks, so what it answers may change during a run.
pub type ReadConsent = dyn Fn(&str) -> Consent + Send + Sync;

/// Whether `action` needs a physical device's opt-in.
#[must_use]
pub fn asks(action: &str) -> bool {
    action == RESET_APP_DATA
        || USER_STATE_ACTIONS.contains(&action)
        || action_level(action) == Some(ActionLevel::Destructive)
}

/// The consent the device registry holds for `device`, an alias, a device
/// name or an identifier, read from disk by this call.
///
/// Any alias of the device that allows them does: the consent is the
/// device's, and taking it back takes it from every alias.
#[must_use]
pub fn recorded(device: &str) -> Consent {
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => return Consent::Unread(format!("the working directory: {e}")),
    };
    // the merged view skips a book that does not open; here that is an
    // answer, not an empty registry
    match unread_book() {
        Some((_, why)) => Consent::Unread(why),
        None => in_registry(&SimRegistry::open_all(&cwd).registry, device),
    }
}

/// The registry the opt-ins are kept in, when it could not be read, and
/// why: the one `SMIX_SIMS_JSON` names, else this machine's. `None` when
/// it reads, and when this machine keeps none.
#[must_use]
pub fn unread_book() -> Option<(std::path::PathBuf, String)> {
    let book = std::env::var_os("SMIX_SIMS_JSON")
        .map(std::path::PathBuf::from)
        .or_else(SimRegistry::machine_dir)?;
    let why = why_unread(&book)?;
    Some((book, why))
}

fn why_unread(book: &std::path::Path) -> Option<String> {
    SimRegistry::load(book).err().map(|e| e.to_string())
}

/// What is said of `device` when the registry at `book` could not be read.
#[must_use]
pub fn unread_registry(book: &std::path::Path, device: &str, why: &str) -> String {
    format!(
        "the device registry {} could not be read, so whether {device} is registered, and \
         what it allows, is not known; nothing was sent to it: {why}",
        book.display()
    )
}

fn in_registry(registry: &SimRegistry, device: &str) -> Consent {
    let Some(named) = registry.lookup(device) else {
        return Consent::NotRegistered;
    };
    let given = registry.all().any(|(_, row)| {
        row.kind.is_physical()
            && row.destructive_opt_in
            && row.udid.eq_ignore_ascii_case(&named.udid)
    });
    if given {
        Consent::Given
    } else {
        Consent::Missing
    }
}

/// [`DeviceControl::allows`] for `control`, with the consent read by `read`.
///
/// # Errors
///
/// As [`DeviceControl::allows`].
pub fn judge<D: DeviceControl + ?Sized>(
    control: &D,
    device: &str,
    action: &str,
    read: &ReadConsent,
) -> Result<(), DeviceControlError> {
    if !asks(action) || !control.is_physical(device) {
        return Ok(());
    }
    // the rule before the capability, as the command line answers: a reader
    // told only that this phone cannot do it goes looking for another route
    answer(device, action, read(device))?;
    no_such_action(control.platform(), action).map_or(Ok(()), Err)
}

/// The refusal of an action this kind of phone does not have, given here
/// so that a caller with several actions hears it before the first.
fn no_such_action(platform: smix_driver::Platform, action: &str) -> Option<DeviceControlError> {
    let (kind, refused): (_, fn(&str) -> DeviceControlError) = match platform {
        smix_driver::Platform::Ios => (DeviceKind::PhysicalIos, crate::devicectl_device::refused),
        smix_driver::Platform::Android => (DeviceKind::PhysicalAndroid, |action| {
            crate::android_refusal::refused_here(action, DeviceKind::PhysicalAndroid)
        }),
    };
    matches!(
        availability(action, kind),
        Some(Availability::RefusedByName { .. })
    )
    .then(|| refused(action))
}

/// Go on, or the refusal to give for `action` on the physical `device`.
///
/// # Errors
///
/// [`DeviceControlError::OptInMissing`] without a consent, and
/// [`DeviceControlError::OptInUnread`] when it could not be read.
pub fn answer(device: &str, action: &str, consent: Consent) -> Result<(), DeviceControlError> {
    let why = match consent {
        Consent::Given => return Ok(()),
        Consent::Unread(why) => {
            return Err(DeviceControlError::OptInUnread {
                action: said(action).to_string(),
                device: device.to_string(),
                why,
            });
        }
        Consent::Missing => refusal(device, action),
        Consent::NotRegistered => format!(
            "{}\nNothing has registered it, which comes first:\n  \
             smix sim register <name> --device {device} --kind physical-ios|physical-android",
            refusal(device, action)
        ),
    };
    Err(DeviceControlError::OptInMissing {
        action: said(action).to_string(),
        device: device.to_string(),
        why,
    })
}

fn refusal(device: &str, action: &str) -> String {
    if USER_STATE_ACTIONS.contains(&action) {
        return format!(
            "{action} would change {device}'s own state — its clipboard, location, \
             photo library or animations — which the person using it keeps after \
             the test. A registered phone allows that only once it is opted in: \
             smix sim allow-destructive --device {device}"
        );
    }
    format!(
        "{}\nRefused before anything was sent to it: {}",
        DestructiveRefused::on(device),
        said(action)
    )
}

/// An action in the words of the person who asked for it.
fn said(action: &str) -> &str {
    match action {
        "uninstall" => "uninstalling the app",
        "keychain_reset" => "resetting the keychain",
        "privacy_reset_all" => "resetting the app's permissions",
        "clear_app_sandbox" => "clearing the app's data",
        "user_defaults_delete" => "deleting the app's user defaults",
        RESET_APP_DATA => "resetting the app's data through its own URL",
        other => other,
    }
}

#[cfg(test)]
mod tests;

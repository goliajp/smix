//! Whether a physical device may be changed in a way its owner would miss:
//! one question, asked where every surface passes, at the time of the action.

use smix_lease::{DestructiveRefused, owners_decision};
use smix_simctl::DeviceControlError;
use smix_simctl::registry::{
    Consent as RegistryConsent, DeviceKind, MergedRegistry, Refusal, SimRegistry,
};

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
    /// The registry calls it virtual, which does not grant consent to a phone.
    Virtual,
    /// It is registered and they are not.
    Missing,
    /// A recorded opt-in does not allow it here.
    Refused(Refusal),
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

/// The consent the device registry holds for the resolved identifier
/// `device`, read from disk by this call.
///
/// Each read uses the registry's answer for the device under every alias.
#[must_use]
pub fn recorded(device: &str) -> Consent {
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => return Consent::Unread(format!("the working directory: {e}")),
    };
    let view = SimRegistry::open_all(&cwd);
    registry_answer(&view, view.consent_for_id(device))
}

/// The device's consent in the same registry view as the caller's lookup.
#[must_use]
pub fn from_registry(view: &MergedRegistry, device: &str) -> Consent {
    registry_answer(view, view.consent(device))
}

fn registry_answer(view: &MergedRegistry, answer: RegistryConsent) -> Consent {
    if let Some((book, why)) = view.unread() {
        return Consent::Unread(format!("{}: {why}", book.display()));
    }
    match answer {
        RegistryConsent::Allowed(proof) if proof.is_physical_grant() => Consent::Given,
        RegistryConsent::Allowed(_) => Consent::Virtual,
        RegistryConsent::Refused(Refusal::NotGranted) => Consent::Missing,
        RegistryConsent::Refused(why) => Consent::Refused(why),
        RegistryConsent::Unregistered => Consent::NotRegistered,
    }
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
    let device = control.authorization_device(device);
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
        Consent::Missing | Consent::Virtual => refusal(device, action),
        Consent::Refused(why) => format!("{}\n{why}", refusal(device, action)),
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
             the test. A registered phone allows that only once it is opted in. {}\n  \
             smix sim allow-destructive --device {device}\n\
             It stays allowed until it is taken back:\n  \
             smix sim revoke-destructive --device {device}",
            owners_decision(device)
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

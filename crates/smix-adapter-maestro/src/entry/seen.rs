//! What a flow takes its device to be, read once before the opt-in is
//! asked and before anything is sent to the device.

use super::*;
use crate::Registration;
use crate::phone_gate::PhoneGate;
use smix_simctl::registry::DeviceKind;
use smix_target::{Phone, Unregistered};

/// What the registry, and where it does not settle it simctl's list, say
/// the flow's device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    /// Registered as this kind.
    Registered(DeviceKind),
    /// A simulator or an emulator the registry does not hold, or one shown
    /// to be one while the registry could not be read.
    Virtual,
    /// Nothing registered it and nothing names it a simulator or an
    /// emulator: a phone, as far as the opt-in goes.
    Unlisted,
    /// Nothing registered it, and what it is was not asked: no step of the
    /// flow needs to know.
    Unasked,
}

impl Seen {
    /// Whether the opt-in is asked for it.
    pub(super) fn is_phone(self) -> bool {
        match self {
            Self::Registered(kind) => kind.is_physical(),
            Self::Unlisted => true,
            Self::Virtual | Self::Unasked => false,
        }
    }
}

/// What the flow's device is, once the registry has been read for it and the
/// opt-in asked when it is a phone, with what keeps the run off a phone that
/// is not registered any more; `None` when no device was named.
pub(super) fn know_the_device(
    args: &FlowArgs,
) -> Result<(Option<Seen>, PhoneGate), (Stopped, StoppedAt)> {
    let needs = needs_of(args);
    let seen = read_the_registry(args, !needs.is_empty())?;
    let gate = PhoneGate::on(args.udid.as_deref().and_then(|udid| match seen? {
        Seen::Unasked => Phone::known(udid),
        seen => seen.is_phone().then(|| Phone::of(udid)),
    }));
    gate.ask()
        .map_err(|why| (Stopped::unregistered(&why, String::new()), at(&why)))?;
    ask_for_the_opt_in(args, seen, &needs).map_err(|s| (s, StoppedAt::AskingForTheOptIn))?;
    Ok((seen, gate))
}

/// Where a run is stopped by `why`, before its first step.
pub(super) fn at(why: &Unregistered) -> StoppedAt {
    match why {
        Unregistered::Absent { .. } => StoppedAt::AskingForTheRegistration,
        Unregistered::Unread { .. } => StoppedAt::ReadingTheRegistry,
    }
}

/// The steps of the flow that need a phone's opt-in. Read on the thread
/// [`read_flow`] left the parser's switches on, with no `.await` between.
fn needs_of(args: &FlowArgs) -> Vec<crate::opt_in::Needs> {
    crate::opt_in::needed(std::slice::from_ref(&args.flow), args.platform)
}

/// Refuse the flow on a phone not opted in to what it does. A library caller
/// of `run_flow` has nobody before this to ask, and a consent taken back
/// since the first flow of a batch stops the next.
fn ask_for_the_opt_in(
    args: &FlowArgs,
    seen: Option<Seen>,
    needs: &[crate::opt_in::Needs],
) -> Result<(), Stopped> {
    let (Some(udid), Some(true)) = (args.udid.as_deref(), seen.map(Seen::is_phone)) else {
        return Ok(());
    };
    crate::opt_in::refuse_for(udid, needs).map_err(|e| {
        let refused = smix_sdk::simctl_to_failure(e);
        Stopped::new(refused.cause, 1, format!("error: {}", refused.message))
    })
}

/// Read the registry for the flow's device, and stop the flow when it could
/// not be read and the device is not shown to be a simulator or an
/// emulator, or when simctl had to be asked and could not be. `needs_opt_in`
/// is whether a step of the flow needs a phone's opt-in: only then is simctl
/// asked about an iOS device the registry was read and does not hold.
/// `None` when no device was named.
fn read_the_registry(
    args: &FlowArgs,
    needs_opt_in: bool,
) -> Result<Option<Seen>, (Stopped, StoppedAt)> {
    let Some(udid) = args.udid.as_deref() else {
        return Ok(None);
    };
    let emulator = smix_sdk::android_serial_is_emulator(udid);
    let seen = match (crate::registered_device(udid), args.platform) {
        (Registration::Registered(kind, _), _) => Seen::Registered(kind),
        (Registration::NotRegistered, FlowPlatform::Android) if emulator => Seen::Virtual,
        (Registration::NotRegistered, FlowPlatform::Android) => Seen::Unlisted,
        (Registration::NotRegistered, FlowPlatform::Ios) if !needs_opt_in => Seen::Unasked,
        (Registration::NotRegistered, FlowPlatform::Ios) => listed(udid, None)?,
        (Registration::Unreadable { .. }, FlowPlatform::Android) if emulator => Seen::Virtual,
        (Registration::Unreadable { book, why }, FlowPlatform::Android) => {
            return Err(unreadable(udid, &book, &why));
        }
        (Registration::Unreadable { book, why }, FlowPlatform::Ios) => {
            match listed(udid, Some((&book, &why)))? {
                Seen::Virtual => Seen::Virtual,
                Seen::Registered(_) | Seen::Unlisted | Seen::Unasked => {
                    return Err(unreadable(udid, &book, &why));
                }
            }
        }
    };
    Ok(Some(seen))
}

/// Whether simctl lists `udid`; `unread` is the registry that could not be
/// read, said beside simctl's failure.
fn listed(udid: &str, unread: Option<(&Path, &str)>) -> Result<Seen, (Stopped, StoppedAt)> {
    match smix_simctl::devices::list_blocking() {
        Ok(listed) if listed.iter().any(|d| d.udid.eq_ignore_ascii_case(udid)) => Ok(Seen::Virtual),
        Ok(_) => Ok(Seen::Unlisted),
        Err(e) => {
            let mut said = format!(
                "error: simctl could not be asked whether {udid} is a simulator, so whether the \
                 flow may change it is not known; nothing was sent to it: {e}"
            );
            if let Some((book, why)) = unread {
                said.push_str(&format!(
                    ". The device registry {} could not be read either: {why}",
                    book.display()
                ));
            }
            let stopped = Stopped::new(Cause::Host, 1, said);
            Err((stopped, StoppedAt::AskingSimctl))
        }
    }
}

fn unreadable(udid: &str, book: &Path, why: &str) -> (Stopped, StoppedAt) {
    let said = smix_sdk::consent::unread_registry(book, udid, why);
    let stopped = Stopped::new(Cause::Host, 1, format!("error: {said}"));
    (stopped, StoppedAt::ReadingTheRegistry)
}

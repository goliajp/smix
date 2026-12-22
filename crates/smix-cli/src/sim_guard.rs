//! The two checks every sim verb passes before it runs: whether the device's kind supports the verb, and whether a destructive verb may touch it.

use crate::CliError;
use crate::SimAction;
use crate::device_kind_of;
use crate::load_registry;
use crate::notification_cmd::NotificationAction;
use crate::sim_device::sim_action_device;
use smix_sdk::device_control::{Availability, availability, command_availability};
use smix_simctl::registry::DeviceKind;

/// Which row of the platform tables answers for a `smix sim` verb.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row {
    /// No device, or this machine's books rather than a device.
    NoDevice,
    /// A row of `ACTION_PLATFORMS`: the verb is a `DeviceControl` method.
    Action(&'static str),
    /// A row of `COMMAND_PLATFORMS`: it is not one.
    Command(&'static str),
}

impl Row {
    /// What the verb does on one kind of device; `None` without a row.
    pub(crate) fn cell(self, kind: DeviceKind) -> Option<Availability> {
        match self {
            Row::NoDevice => None,
            Row::Action(name) => availability(name, kind),
            Row::Command(name) => command_availability(name, kind),
        }
    }
}

/// The row that says where a verb works and, where it does not, why.
///
/// Exhaustive on purpose: a new verb does not compile until somebody says
/// which row answers for it. The CLI used to keep lists of its own beside
/// the tables, and they disagreed with them in five places by 10.2, every
/// one of them the CLI refusing something the backend carries out.
pub(crate) fn row_of(action: &SimAction) -> Row {
    match action {
        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register(..)
        | SimAction::Resolve { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive(..)
        | SimAction::RevokeDestructive(..) => Row::NoDevice,

        SimAction::Screenshot { .. } => Row::Action("screenshot"),
        SimAction::Launch { .. } => Row::Action("launch"),
        SimAction::Terminate(_) => Row::Action("terminate"),
        SimAction::Install { .. } => Row::Action("install"),
        SimAction::Uninstall { .. } => Row::Action("uninstall"),
        SimAction::ClearData(_) => Row::Action("clear_app_sandbox"),
        SimAction::Openurl { .. } => Row::Action("open_url"),
        SimAction::Permission(_) => Row::Action("set_permission"),
        SimAction::Push(_) => Row::Action("send_push"),
        SimAction::KeychainReset { .. } => Row::Action("keychain_reset"),
        SimAction::Reverse { .. } => Row::Action("reverse_port"),
        SimAction::Wake { .. } => Row::Action("wake"),
        SimAction::StayAwake { .. } => Row::Action("set_stay_awake"),
        SimAction::Frontmost { .. } => Row::Action("frontmost_app"),
        SimAction::Crashes { .. } => Row::Action("crash_reports"),

        SimAction::Boot { .. } => Row::Command("power_on"),
        SimAction::Shutdown { .. } => Row::Command("power_off"),
        SimAction::Erase { .. } => Row::Command("erase"),
        SimAction::Delete { .. } => Row::Command("delete"),
        SimAction::Repair { .. } => Row::Command("repair_posterboard"),
        SimAction::Posture { .. } => Row::Command("set_posture"),
        SimAction::Lock(_) => Row::Command("lock"),
        SimAction::Notification(args) => match args.action {
            NotificationAction::List { .. } => Row::Command("notifications"),
            NotificationAction::Tap { .. } => Row::Command("open_notification"),
        },
        // not `lay_for_orientation`: that is an emulator's gravity sensor
        // alone, and the turn itself is the runner's
        SimAction::Orientation(_) => Row::Command("turn"),
        SimAction::Accessibility(_) => Row::Command("accessibility"),
        SimAction::Settings(_) | SimAction::Locale(_) => Row::Command("settings"),
        SimAction::Navigation(_) => Row::Command("navigation"),
        SimAction::Split(_) => Row::Command("split_screen"),
        SimAction::Keyboard(_) => Row::Command("hardware_keyboard"),
        SimAction::Log(_) => Row::Command("app_log"),
        SimAction::Exec { .. } => Row::Command("exec"),
    }
}

/// Refuse a verb this device kind has no path for, naming what does.
pub(crate) fn guard_sim_verb(action: &SimAction, device: &str) -> Result<(), CliError> {
    let Some(why) = refusal_for(action, device, device_kind_of(device)) else {
        return Ok(());
    };
    // the kind of a reference nobody registered, or of an alias two books give
    // to two devices, is a guess until the device is resolved
    let books = load_registry();
    if books.registry.lookup(device).is_none() || books.resolve_ref(device).is_err() {
        crate::device_resolve::address(device)?;
    }
    // the caller asked for what this kind of device cannot do
    Err(CliError::said(smix_error::Cause::Flow, why))
}

/// What the tables say of a verb on this kind of device, when they refuse.
///
/// Split from [`guard_sim_verb`] so the sentence can be read without a
/// registry: the guard resolves the kind from whatever this machine has
/// recorded, and a test of the wording that went through it would pass
/// or fail on that.
pub(crate) fn refusal_for(action: &SimAction, device: &str, kind: DeviceKind) -> Option<String> {
    row_of(action).cell(kind)?.refusal(device)
}

/// Whether this verb can take something away from a device somebody
/// carries.
///
/// Named here, once, so the test that requires every variant to be
/// classified reads the same judgement the runtime uses. `exec` is on
/// the list because it runs an arbitrary command: whatever the worst
/// thing that command can do is, this verb can do it.
pub(crate) fn destroys(action: &SimAction) -> Option<&'static str> {
    // Exhaustive, for the reason `row_of` is: a new verb has
    // to say whether it destroys something before this compiles. As a
    // `matches!` it listed four verbs and called everything else safe,
    // and `exec` — which runs an arbitrary command on the device — was
    // absent from that list for as long as it existed. A gate whose
    // default answer is "harmless" is one nobody has to remember to
    // update, which is the same as not having it.
    match action {
        SimAction::Erase { .. } => Some("erase"),
        // takes the simulator's wallpaper and clock face
        SimAction::Repair { .. } => Some("repair"),
        SimAction::Uninstall { .. } => Some("uninstall"),
        SimAction::ClearData(_) => Some("clear-data"),
        SimAction::KeychainReset { .. } => Some("keychain-reset"),
        // removes the whole device
        SimAction::Delete { .. } => Some("delete"),
        SimAction::Exec { .. } => Some("exec"),
        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register(..)
        | SimAction::Resolve { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive(..)
        | SimAction::RevokeDestructive(..)
        | SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Screenshot { .. }
        // A fold is undone by the next fold.
        | SimAction::Posture { .. }
        | SimAction::Launch { .. }
        | SimAction::Terminate(_)
        | SimAction::Install { .. }
        | SimAction::Openurl { .. }
        // A route to this machine takes nothing off the device.
        | SimAction::Reverse { .. }
        // Arranging the screen and reading what is on it. The two
        // writers change a setting the same verb changes back; the two
        // readers change nothing at all.
        | SimAction::Wake { .. }
        | SimAction::StayAwake { .. }
        | SimAction::Frontmost { .. }
        | SimAction::Crashes { .. }
        | SimAction::Log(_)
        | SimAction::Split(_)
        // A permission grant is the app's, and revoking is the same
        // verb with the other argument. `privacy_reset_all` is the
        // destructive one, and it is not this.
        | SimAction::Permission(_)
        | SimAction::Push(_)
        | SimAction::Notification(_)
        | SimAction::Lock(_)
        | SimAction::Accessibility(_)
        | SimAction::Settings(_)
        | SimAction::Navigation(_)
        | SimAction::Orientation(_)
        | SimAction::Keyboard(_)
        | SimAction::Locale(_) => None,
    }
}

/// The governance gate, for every verb, before any of them runs.
///
/// It used to be called inside three match arms, and the comment above
/// `guard_sim_verb` had already explained why that fails: "putting it
/// inside the arms would mean remembering it in each — and the arms
/// that most needed it are exactly the ones nobody remembered." `exec`
/// was one nobody remembered.
///
/// Before `guard_sim_verb`, deliberately. Both refuse a destructive
/// verb on a physical device, but they answer different questions —
/// this one says the rule and how to lift it, the other says simctl
/// cannot reach that device. A reader told the second learns a plumbing
/// detail and goes looking for another route; a reader told the first
/// learns the rule. The device was safe either way only because simctl
/// happens not to reach phones, which the guard's own comment noted
/// "stopped holding the day a `devicectl` path appeared".
pub(crate) fn guard_destructive_action(action: &SimAction) -> Result<(), CliError> {
    let (Some(verb), Some(device)) = (destroys(action), sim_action_device(action)) else {
        return Ok(());
    };
    // an unregistered AVD name is checked against the creation record by delete
    let view = load_registry();
    let answer = smix_sdk::consent::from_registry(&view, device);
    if answer == smix_sdk::consent::Consent::Virtual {
        return Ok(());
    }
    if let SimAction::Delete { .. } = action
        && answer == smix_sdk::consent::Consent::NotRegistered
    {
        return Ok(());
    }
    if answer == smix_sdk::consent::Consent::NotRegistered {
        return crate::destructive_consent::only_if_virtual(&view, device);
    }
    if matches!(answer, smix_sdk::consent::Consent::Unread(_))
        && crate::host::host()
            .platform_calls_it_virtual(device)
            .is_ok()
    {
        return Ok(());
    }
    smix_sdk::consent::answer(device, &format!("smix sim {verb}"), answer)
        .map_err(|e| CliError::said(crate::error::simctl_cause(&e), e.to_string()))
}

mod by_name;
#[cfg(test)]
pub(crate) use by_name::sim_commands_of;
pub(crate) use by_name::sim_row_named;

#[cfg(test)]
pub(crate) mod every_verb;

#[cfg(test)]
mod one_row_each;

#[cfg(test)]
mod tests;

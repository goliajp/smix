//! The two checks every sim verb passes before it runs: whether the device's kind supports the verb, and whether a destructive verb may touch it.

use crate::CliError;
use crate::SimAction;
use crate::device_kind_of;
use crate::load_registry;
use crate::sim_device::sim_action_device;

/// Which device kinds each `smix sim` verb can actually act on.
pub(crate) fn sim_verb_supports(
    action: &SimAction,
) -> Option<Vec<smix_simctl::registry::DeviceKind>> {
    use DeviceKind::{Emulator, Simulator};
    use smix_simctl::registry::DeviceKind;

    // Derived, not written down again. Every verb that is a
    // `DeviceControl` method takes its answer from the platform table,
    // which is reconciled against the implementations themselves.
    //
    // The two lists used to be kept apart, and by 10.2 they disagreed in
    // five places -- every one of them the CLI refusing something the
    // backend carries out. `launch`, `terminate` and `openurl` were
    // simulator-only while `AndroidDeviceControl` ran all three through
    // `am`; `install` excluded a registered iPhone after
    // `DevicectlClient::install` was wired; `keychain-reset` claimed one
    // the table refuses. A consumer met the first of those on a handset,
    // and read "this command runs through simctl" as a report that the
    // install they had just run had broken something.
    if let Some(table_action) = table_action_of(action) {
        return Some(
            DeviceKind::ALL
                .iter()
                .copied()
                .filter(|kind| {
                    smix_sdk::device_control::availability(table_action, *kind)
                        == Some(smix_sdk::device_control::Availability::Works)
                })
                .collect(),
        );
    }

    // What is left is the verbs that are not device-control methods, so
    // the table has no row to derive from. Exhaustive, deliberately:
    // adding a verb will not compile until somebody says which devices
    // it works on. The alternative is a hand-kept list of "the verbs I
    // remembered to check", which is how `capsule up` came to run
    // `simctl boot` against an emulator and sit there until it timed out
    // 120 seconds later, reporting the timeout rather than the mistake.
    //
    // `None`: no device, or the registry rather than a device. Both virtual
    // kinds power on and off; a phone's power state is never decided here.
    const POWERABLE: &[DeviceKind] = &[Simulator, Emulator];
    // simctl and nothing else: an emulator's counterparts are not wired
    // here, and pretending otherwise ends in a 120-second timeout.
    const SIMCTL: &[DeviceKind] = &[Simulator];
    Some(
        match action {
            // No device, or the registry rather than the device.
            SimAction::List { .. }
            | SimAction::Budget(_)
            | SimAction::Create(_)
            | SimAction::Register(..)
            | SimAction::AllowDestructive { .. }
            | SimAction::Unregister { .. }
            | SimAction::Resolve { .. } => return None,
            // judged by `sim log` itself once the device is resolved, from
            // the platform table: this guard runs first, and takes an
            // unregistered phone for a simulator
            SimAction::Log(_) => return None,

            SimAction::Boot { .. } | SimAction::Shutdown { .. } | SimAction::Delete { .. } => {
                POWERABLE
            }
            // both runners turn the display; both kinds have a night mode
            SimAction::Orientation(_) => POWERABLE,
            // a phone's accessibility and language are its owner's
            SimAction::Accessibility(_) | SimAction::Settings(_) | SimAction::Locale(_) => POWERABLE,
            // a phone's notifications and pushes are its owner's
            SimAction::Push(_) | SimAction::Notification(_) | SimAction::Lock(_) => POWERABLE,
            // the navbar overlays; a phone's own navigation is its owner's
            SimAction::Navigation(_) => &[Emulator],
            // a phone's windows are its owner's
            SimAction::Split(_) => &[Emulator],

            SimAction::Erase { .. }
            | SimAction::Repair { .. }
            | SimAction::Keyboard(_)
            | SimAction::Exec { .. }
            // A hinge exists on a foldable simulator, through CoreSimulator.
            | SimAction::Posture { .. } => SIMCTL,

            // Answered above, from the table.
            SimAction::Screenshot { .. }
            | SimAction::KeychainReset { .. }
            | SimAction::Uninstall { .. }
            | SimAction::ClearData(_)
            | SimAction::Install { .. }
            | SimAction::Reverse { .. }
            | SimAction::Wake { .. }
            | SimAction::StayAwake { .. }
            | SimAction::Frontmost { .. }
            | SimAction::Crashes { .. }
            | SimAction::Permission(_)
            | SimAction::Launch { .. }
            | SimAction::Terminate(_)
            | SimAction::Openurl { .. } => unreachable!("answered by the platform table"),
        }
        .to_vec(),
    )
}

/// Which entry of the platform table answers for this verb, if any.
///
/// Exhaustive on purpose, like its two neighbours: a new verb has to
/// say whether the table already holds a sentence for it.
///
/// Only `reverse` maps today, and the rest are `None` deliberately —
/// not because nothing else could. The generic sentence below says
/// "this command runs through simctl", which is true of the verbs that
/// do and false of any verb that does not; `reverse` is the first of
/// the second kind, and pointing it at the table is what keeps the
/// refusal honest. Mapping the others is a change to what every one of
/// them says, and belongs with somebody reading each in turn.
pub(crate) fn table_action_of(action: &SimAction) -> Option<&'static str> {
    match action {
        SimAction::Reverse { .. } => Some("reverse_port"),
        SimAction::Wake { .. } => Some("wake"),
        SimAction::StayAwake { .. } => Some("set_stay_awake"),
        SimAction::Permission(_) => Some("set_permission"),
        SimAction::Frontmost { .. } => Some("frontmost_app"),
        SimAction::Crashes { .. } => Some("crash_reports"),
        // The lifecycle verbs. Each has a row because each is a
        // `DeviceControl` method with real implementations behind it,
        // and pointing at the row is what stopped the CLI keeping a
        // second opinion about where they work.
        SimAction::Launch { .. } => Some("launch"),
        SimAction::Terminate(_) => Some("terminate"),
        SimAction::Install { .. } => Some("install"),
        SimAction::Uninstall { .. } => Some("uninstall"),
        SimAction::ClearData(_) => Some("clear_app_sandbox"),
        SimAction::Openurl { .. } => Some("open_url"),
        SimAction::Screenshot { .. } => Some("screenshot"),
        SimAction::KeychainReset { .. } => Some("keychain_reset"),
        // No row, because none of these is a `DeviceControl` method:
        // powering a device, erasing it, turning it, and the device
        // settings. Their refusals are built from their own support
        // list instead, by `refusal_for`.
        SimAction::Posture { .. } | SimAction::Orientation(_) => None,
        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register(..)
        | SimAction::Resolve { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive { .. }
        | SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Delete { .. }
        | SimAction::Erase { .. }
        | SimAction::Repair { .. }
        | SimAction::Accessibility(_)
        | SimAction::Settings(_)
        | SimAction::Navigation(_)
        | SimAction::Locale(_)
        | SimAction::Keyboard(_)
        | SimAction::Push(_)
        | SimAction::Notification(_)
        | SimAction::Lock(_)
        | SimAction::Log(_)
        | SimAction::Split(_)
        | SimAction::Exec { .. } => None,
    }
}

/// Refuse a verb this device kind has no path for, naming what does.
pub(crate) fn guard_sim_verb(action: &SimAction, device: &str) -> Result<(), CliError> {
    let Some(kinds) = sim_verb_supports(action) else {
        return Ok(());
    };
    let kind = device_kind_of(device);
    if kinds.contains(&kind) {
        return Ok(());
    }
    // the caller asked for what this kind of device cannot do
    Err(CliError::said(
        smix_error::Cause::Flow,
        refusal_for(action, device, kind),
    ))
}

/// What to say when a verb has no path on this kind of device.
///
/// Split from [`guard_sim_verb`] so the sentence can be read without a
/// registry: the guard resolves the kind from whatever this machine has
/// recorded, and a test of the wording that went through it would pass
/// or fail on that.
pub(crate) fn refusal_for(
    action: &SimAction,
    device: &str,
    kind: smix_simctl::registry::DeviceKind,
) -> String {
    use smix_simctl::registry::DeviceKind;
    // The table's own words when it has them: it is where every other
    // refusal's wording lives, and it says why *this* device cannot and
    // where the caller should go instead.
    if let Some(table_action) = table_action_of(action)
        && let Some(smix_sdk::device_control::Availability::RefusedByName { why, instead }) =
            smix_sdk::device_control::availability(table_action, kind)
    {
        return refused_by_name(device, why, instead);
    }
    // What is left has no row, so the sentence is built from the verb's
    // own support list rather than asserting a tool.
    //
    // It used to say "this command runs through simctl", which is true
    // of the six verbs that do and false of every verb that does not,
    // and it carried a line about `runner up` on any Android device --
    // advice about a different verb entirely. A consumer ran
    // `smix sim launch` after installing an app, met that paragraph, and
    // read it as a report that the install had taken their runner down.
    let name_of = |kind| match kind {
        DeviceKind::Simulator => "an iOS Simulator",
        DeviceKind::Emulator => "an Android emulator",
        DeviceKind::PhysicalIos => "a physical iPhone or iPad",
        DeviceKind::PhysicalAndroid => "a physical Android device",
    };
    let works_on = sim_verb_supports(action)
        .unwrap_or_default()
        .into_iter()
        .map(name_of)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{device} is {}, and this command has no path to it.\nIt works on: {works_on}.",
        name_of(kind)
    )
}

/// A table cell's refusal as the caller reads it.
pub(crate) fn refused_by_name(device: &str, why: &str, instead: &str) -> String {
    format!("{device} cannot do this: {why}\nInstead: {instead}")
}

/// Refuse a destructive action on a physical device that has not opted in.
///
/// Reads the class out of the registry and hands the one bit that matters
/// to `smix_lease::may_destroy`, which is where the rule lives. An
/// unregistered ref is not gated here — resolution already refused it, and
/// a second refusal with a different reason would be confusing.
/// Whether this verb can take something away from a device somebody
/// carries.
///
/// Named here, once, so the test that requires every variant to be
/// classified reads the same judgement the runtime uses. `exec` is on
/// the list because it runs an arbitrary command: whatever the worst
/// thing that command can do is, this verb can do it.
pub(crate) fn is_destructive(action: &SimAction) -> bool {
    // Exhaustive, for the reason `sim_verb_supports` is: a new verb has
    // to say whether it destroys something before this compiles. As a
    // `matches!` it listed four verbs and called everything else safe,
    // and `exec` — which runs an arbitrary command on the device — was
    // absent from that list for as long as it existed. A gate whose
    // default answer is "harmless" is one nobody has to remember to
    // update, which is the same as not having it.
    match action {
        SimAction::Erase { .. }
        // takes the simulator's wallpaper and clock face
        | SimAction::Repair { .. }
        | SimAction::Uninstall { .. }
        | SimAction::ClearData(_)
        | SimAction::KeychainReset { .. }
        // removes the whole device
        | SimAction::Delete { .. }
        | SimAction::Exec { .. } => true,

        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register(..)
        | SimAction::Resolve { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive { .. }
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
        | SimAction::Locale(_) => false,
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
    if !is_destructive(action) {
        return Ok(());
    }
    let Some(device) = sim_action_device(action) else {
        return Ok(());
    };
    guard_destructive(device)
}

pub(crate) fn guard_destructive(device_ref: &str) -> Result<(), CliError> {
    let reg = load_registry().registry;
    let Some(sim) = reg.lookup(device_ref) else {
        // Not registered, and still here — so `resolve_device` let it
        // through, which it only does for a simulator the platform
        // lists. Those were never gated: erasing one costs a minute of
        // rebuilding.
        //
        // This used to be the gate's blind spot rather than its
        // conclusion: an unregistered device of *any* kind was waved
        // through, and what stopped a phone was `simctl` refusing to
        // recognise it downstream. That is a property of the executor,
        // not of this guard, and it stopped holding the day a
        // `devicectl` path appeared.
        return Ok(());
    };
    smix_lease::may_destroy(
        device_ref,
        smix_lease::DeviceClass {
            physical: sim.kind.is_physical(),
            destructive_opt_in: sim.destructive_opt_in,
        },
    )
    // the one refusal: a physical device nobody opted in, named by the caller
    .map_err(|e| CliError::said(smix_error::Cause::Flow, e.to_string()))
}

#[cfg(test)]
mod every_verb;

#[cfg(test)]
mod tests;

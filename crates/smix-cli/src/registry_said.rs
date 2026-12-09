//! What the registry holds after `sim register`, `sim unregister` or
//! `sim allow-destructive` wrote to it: read again from disk, not taken
//! from the write having returned.

use crate::outcome::{Device, Verified, changes, fields};

/// The registry's row for `alias` as it is on disk now: the device it
/// names, and whether destructive actions are allowed on it.
pub(crate) fn registry_row(alias: &str) -> Option<(Device, bool)> {
    crate::host::forget();
    let view = crate::load_registry();
    view.registry
        .all()
        .find(|(name, _)| *name == alias)
        .map(|(_, sim)| {
            let device = Device {
                id: sim.udid.clone(),
                kind: sim.kind,
            };
            (device, sim.destructive_opt_in)
        })
}

fn no_row(alias: &str) -> Verified {
    Verified::No(format!("the registry has no {alias} when read again"))
}

/// The runner bundle id prefix the registry holds for `alias` now.
fn bundle_prefix(alias: &str) -> Option<String> {
    crate::load_registry()
        .registry
        .lookup(alias)
        .and_then(|sim| sim.runner_bundle_prefix.clone())
}

/// Read the registry again and say what it now holds for `alias`.
pub(crate) fn registered(alias: &str, id: &str) {
    match registry_row(alias) {
        Some((device, allowed)) => {
            let verified = if device.id.eq_ignore_ascii_case(id) {
                Verified::read_as_asked(&device.id)
            } else {
                Verified::No(format!("the registry has {alias} as {}", device.id))
            };
            let mut after = fields!({ "alias": alias, "destructiveAllowed": allowed });
            // shown when the device has one
            if let Some(prefix) = bundle_prefix(alias) {
                after.insert("runnerBundlePrefix".into(), prefix.into());
            }
            changes::SIM_REGISTER
                .done(Some(device), verified)
                .after(&after)
        }
        None => changes::SIM_REGISTER.done(None, no_row(alias)),
    }
    .print();
}

/// Read the registry again and say whether destruction is allowed on `alias`.
pub(crate) fn allowed(alias: &str) {
    match registry_row(alias) {
        Some((device, allowed)) => {
            let verified = if allowed {
                Verified::read_as_asked(&allowed)
            } else {
                Verified::No(format!("the registry still refuses them on {alias}"))
            };
            changes::SIM_ALLOW_DESTRUCTIVE
                .done(Some(device), verified)
                .after(&fields!({ "alias": alias, "destructiveAllowed": allowed }))
        }
        None => changes::SIM_ALLOW_DESTRUCTIVE.done(None, no_row(alias)),
    }
    .print();
}

/// Read the registry again and say `alias` is gone from it.
pub(crate) fn unregistered(alias: &str, was: Device) {
    let row = registry_row(alias);
    let verified = match &row {
        None => Verified::read_as_asked(&row),
        Some((still, _)) => Verified::No(format!("the registry still has {alias} as {}", still.id)),
    };
    changes::SIM_UNREGISTER.done(Some(was), verified).print();
}

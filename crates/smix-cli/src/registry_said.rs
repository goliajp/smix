//! What the registry holds after `sim register`, `sim unregister`,
//! `sim allow-destructive` or `sim revoke-destructive` wrote to it: read
//! again from disk, not taken from the write having returned.

use crate::destructive_consent::shown;
use crate::outcome::{Device, Verified, changes, fields};
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::registry::MergedRegistry;

fn no_row(alias: &str) -> Verified {
    Verified::differs(
        Cause::Smix,
        ReadValue::flag(false),
        format!("the registry has no {alias} when read again"),
    )
}

/// Read the registry again and say what it now holds for `alias`.
pub(crate) fn registered(alias: &str, id: &str) {
    let view = match this_machine_s() {
        Ok(view) => view,
        Err(unread) => {
            changes::SIM_REGISTER
                .done(None, Verified::unread(unread))
                .print();
            return;
        }
    };
    match row_in(&view, alias) {
        Some((device, allowed)) => {
            let mut verified = if device.id.eq_ignore_ascii_case(id) {
                Verified::read_as_asked(&device.id)
            } else {
                Verified::differs(
                    Cause::Smix,
                    ReadValue::of(device.id.as_str().into()),
                    format!("the registry has {alias} as {}", device.id),
                )
            };
            let mut after = fields!({ "alias": alias, "destructiveAllowed": allowed });
            // shown when the device has one, read from where it is kept
            match crate::stored_prefix::stored(device.kind, &device.id) {
                Ok(Some(prefix)) => {
                    after.insert("runnerBundlePrefix".into(), prefix.into());
                }
                Ok(None) => {}
                Err(unread) => verified = Verified::unread(unread),
            }
            changes::SIM_REGISTER
                .done(Some(device), verified)
                .after(&after)
        }
        None => changes::SIM_REGISTER.done(None, no_row(alias)),
    }
    .print();
}

/// This machine's registry read again from disk, without the old book of the
/// checkout this runs in: an opt-in is recorded nowhere else.
fn this_machine_s() -> Result<MergedRegistry, String> {
    crate::registry_path()
        .map_err(|e| e.to_string())
        .and_then(|path| MergedRegistry::of_machine(&path).map_err(|e| e.to_string()))
        .map_err(|e| format!("the registry could not be read afterwards: {e}"))
}

/// The device `alias` names in `view`, and whether the opt-in is on for it.
fn row_in(view: &MergedRegistry, alias: &str) -> Option<(Device, bool)> {
    let row = view.registry.sims().get(alias)?;
    let device = Device {
        id: row.udid.clone(),
        kind: row.kind,
    };
    Some((device, shown(view, alias)))
}

/// What was recorded for the destructive actions of the phone just
/// registered as `alias`: refused, or the answer it had under another name.
pub(crate) fn registered_phone(alias: &str) -> String {
    let allowed = this_machine_s().map(|view| shown(&view, alias));
    match allowed {
        Ok(true) => format!(
            "destructive actions are allowed on it, as they were before, until \
             `smix sim revoke-destructive --device {alias}`"
        ),
        Ok(false) => format!(
            "destructive actions are refused on it until \
             `smix sim allow-destructive --device {alias}`"
        ),
        Err(unread) => format!("whether destructive actions are allowed on it: {unread}"),
    }
}

/// What reading the opt-in of a device again found: the device, what that
/// says of the change, and whether destruction is allowed now when it was read.
type OptInRead = (Option<Device>, Verified, Option<bool>);

fn opt_in(alias: &str, allowed: bool) -> serde_json::Map<String, serde_json::Value> {
    fields!({ "alias": alias, "destructiveAllowed": allowed })
}

/// Read the registry again and say whether destruction is allowed on
/// `alias`. Returns whether it was read and is.
pub(crate) fn allowed(alias: &str) -> bool {
    let (device, verified, now) = granted(alias, this_machine_s());
    let after = now.map(|now| opt_in(alias, now));
    changes::SIM_ALLOW_DESTRUCTIVE
        .done(device, verified)
        .after_read(after.as_ref())
        .print();
    now == Some(true)
}

fn granted(alias: &str, read: Result<MergedRegistry, String>) -> OptInRead {
    let view = match read {
        Ok(view) => view,
        Err(unread) => return (None, Verified::unread(unread), None),
    };
    let Some((device, allowed)) = row_in(&view, alias) else {
        return (None, no_row(alias), None);
    };
    let verified = if allowed {
        Verified::read_as_asked(&allowed)
    } else {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(allowed.into()),
            format!("the registry still refuses them on {alias}"),
        )
    };
    (Some(device), verified, Some(allowed))
}

/// Whether the opt-in is still on for the device `alias` names, under any
/// of its names, and that as the read back of a revoke: a name left with it
/// opens the phone again as soon as the others are gone.
fn still_allowed(view: &MergedRegistry, alias: &str) -> (bool, Verified) {
    let by = view.recorded_opt_in(alias).unwrap_or_default().on;
    let allowed = !by.is_empty();
    let verified = if allowed {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(allowed.into()),
            format!("the registry still has the opt-in on {}", by.join(", ")),
        )
    } else {
        Verified::read_as_asked(&allowed)
    };
    (allowed, verified)
}

/// Read the registry again and say whether destruction is still allowed on
/// the device `alias` names, under any alias; `had` is what was read before.
/// Returns whether it was read and none allows it.
pub(crate) fn revoked(alias: &str, had: bool) -> bool {
    let (device, verified, now) = taken_back(alias, this_machine_s());
    let after = now.map(|now| opt_in(alias, now));
    changes::SIM_REVOKE_DESTRUCTIVE
        .done(device, verified)
        .before(&opt_in(alias, had))
        .after_read(after.as_ref())
        .print();
    now == Some(false)
}

fn taken_back(alias: &str, read: Result<MergedRegistry, String>) -> OptInRead {
    let view = match read {
        Ok(view) => view,
        Err(unread) => return (None, Verified::unread(unread), None),
    };
    let Some((device, _)) = row_in(&view, alias) else {
        return (None, no_row(alias), None);
    };
    let (allowed, verified) = still_allowed(&view, alias);
    (Some(device), verified, Some(allowed))
}

/// Read the registry again and say `alias` is gone from it.
pub(crate) fn unregistered(alias: &str, was: Device) {
    let row = match this_machine_s() {
        Ok(view) => row_in(&view, alias),
        Err(unread) => {
            let unread = Verified::unread(unread);
            changes::SIM_UNREGISTER.done(Some(was), unread).print();
            return;
        }
    };
    let verified = match &row {
        None => Verified::read_as_asked(&row),
        Some((still, _)) => Verified::differs(
            Cause::Smix,
            ReadValue::flag(true),
            format!("the registry still has {alias} as {}", still.id),
        ),
    };
    changes::SIM_UNREGISTER.done(Some(was), verified).print();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registry that could not be read again says nothing was seen, not
    /// that no alias allows.
    #[test]
    fn an_opt_in_that_could_not_be_read_again_is_not_verified() {
        let unread = || Err("the registry could not be read afterwards: EIO".to_string());
        for (device, verified, now) in [taken_back("one", unread()), granted("one", unread())] {
            assert_eq!((device, now), (None, None));
            assert_eq!(
                verified.why(),
                Some("the registry could not be read afterwards: EIO")
            );
        }
    }

    /// A revoke whose write did not land on one alias is not read as done,
    /// and another device's opt-in is not this one's.
    #[test]
    fn a_revoke_is_done_only_when_no_alias_of_the_device_allows() {
        let view = |rows: &[(&str, &str, bool)]| {
            let dir = tempfile::tempdir().expect("a temp dir");
            let store = smix_store::Store::open(dir.path()).expect("opens");
            for (alias, id, allowed) in rows {
                let row = serde_json::json!({
                    "udid": id, "kind": "physicalAndroid", "deviceName": alias,
                    "runtime": "", "deviceType": "", "destructiveOptIn": allowed,
                });
                store.sims().put_json(alias, &row).expect("puts");
            }
            store.sync().expect("syncs");
            drop(store);
            MergedRegistry::of_machine(dir.path()).expect("loads")
        };
        let other = ("other", "FAKESAID02", true);
        let left = view(&[
            ("one", "FAKESAID01", false),
            ("two", "FAKESAID01", true),
            other,
        ]);
        let (allowed, verified) = still_allowed(&left, "one");
        assert!(allowed);
        assert_eq!(
            verified.why(),
            Some("the registry still has the opt-in on two")
        );
        let none = view(&[
            ("one", "FAKESAID01", false),
            ("two", "FAKESAID01", false),
            other,
        ]);
        let (allowed, verified) = still_allowed(&none, "one");
        assert!(!allowed);
        assert_eq!(verified.why(), None);
    }

    #[test]
    fn a_registration_the_registry_lacks_fails() {
        crate::outcome::held::result_fails_on_what_it_read(
            changes::SIM_REGISTER.done(None, no_row("phone")),
            "sim register",
        );
    }
}

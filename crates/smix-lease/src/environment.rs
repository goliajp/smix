//! What a run changed about a device's environment, and what it was before.
//!
//! A flow's `setEnvironment` restores what it changed when the run ends.
//! A run that is killed never gets there, so the values from before are
//! kept in the device's ledger as they are changed: `smix cleanup` puts
//! them back from there, and `smix status` shows the device as changed
//! and by whom.

use serde::{Deserialize, Serialize};

use crate::Resource;
use crate::store::{self, LeaseDir, LeaseError};

/// One setting a run changed, and its value before the run touched it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvChange {
    /// Which setting: `appearance`, `textSize`, `timeZone`, `locale`,
    /// `network`.
    pub setting: String,
    /// Its value before, as the device reported it.
    pub before: String,
    /// The app a per-app setting (Android's app locale) belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

/// `changes` with `change` added. A setting changed twice keeps the value
/// from before the first change: that is the one to put back.
#[must_use]
pub fn with_change(changes: &[EnvChange], change: EnvChange) -> Vec<EnvChange> {
    let mut out = changes.to_vec();
    if !out.iter().any(|c| same_setting(c, &change)) {
        out.push(change);
    }
    out
}

/// What each setting was before the run that changed it, in words.
#[must_use]
pub fn were(changes: &[EnvChange]) -> String {
    let was: Vec<String> = changes
        .iter()
        .map(|c| match &c.app {
            Some(app) => format!("{} of {app} was {:?}", c.setting, c.before),
            None => format!("{} was {:?}", c.setting, c.before),
        })
        .collect();
    was.join(", ")
}

/// The changes recorded against `device_id`, oldest first.
///
/// # Errors
///
/// The ledger could not be read.
pub fn recorded(dir: &LeaseDir, device_id: &str) -> Result<Vec<EnvChange>, LeaseError> {
    Ok(store::read(dir, device_id)?
        .and_then(|l| {
            l.known_resources().find_map(|r| match r {
                Resource::Environment { changes } => Some(changes.clone()),
                _ => None,
            })
        })
        .unwrap_or_default())
}

/// Write `change` into `device_id`'s ledger before the setting is changed.
/// The change that is kept: an earlier run's, when one left this setting
/// changed.
///
/// # Errors
///
/// The ledger could not be read or written.
pub fn record(dir: &LeaseDir, device_id: &str, change: EnvChange) -> Result<EnvChange, LeaseError> {
    let changes = with_change(&recorded(dir, device_id)?, change.clone());
    let kept = changes.iter().find(|c| same_setting(c, &change)).cloned();
    store::add_resource(dir, device_id, Resource::Environment { changes })?;
    Ok(kept.unwrap_or(change))
}

fn same_setting(a: &EnvChange, b: &EnvChange) -> bool {
    a.setting == b.setting && a.app == b.app
}

/// Forget `those` once they are put back, and keep what another run changed.
///
/// # Errors
///
/// The ledger could not be read or written.
pub fn forget_those(
    dir: &LeaseDir,
    device_id: &str,
    those: &[EnvChange],
) -> Result<(), LeaseError> {
    let mut changes = recorded(dir, device_id)?;
    changes.retain(|c| !those.iter().any(|gone| same_setting(c, gone)));
    if changes.is_empty() {
        return forget(dir, device_id);
    }
    store::add_resource(dir, device_id, Resource::Environment { changes })
}

/// Forget every change once they are put back.
///
/// # Errors
///
/// The ledger could not be read or written.
pub fn forget(dir: &LeaseDir, device_id: &str) -> Result<(), LeaseError> {
    store::drop_resource_kind(
        dir,
        device_id,
        &Resource::Environment {
            changes: Vec::new(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(setting: &str, before: &str) -> EnvChange {
        EnvChange {
            setting: setting.into(),
            before: before.into(),
            app: None,
        }
    }

    #[test]
    fn a_setting_changed_twice_keeps_the_first_before() {
        let once = with_change(&[], change("appearance", "light"));
        let twice = with_change(&once, change("appearance", "dark"));
        assert_eq!(twice, vec![change("appearance", "light")]);
    }

    #[test]
    fn different_settings_and_apps_are_kept_apart() {
        let mut a = change("locale", "en-US");
        a.app = Some("a.b".into());
        let mut b = change("locale", "");
        b.app = Some("c.d".into());
        let all = with_change(
            &with_change(&[a.clone()], b.clone()),
            change("timeZone", "UTC"),
        );
        assert_eq!(all, vec![a, b, change("timeZone", "UTC")]);
    }

    #[test]
    fn changes_are_kept_and_forgotten_in_the_ledger() {
        let t = tempfile::tempdir().expect("tempdir");
        let d = LeaseDir::at(t.path());
        record(&d, "emulator-6554", change("appearance", "no")).expect("record");
        record(&d, "emulator-6554", change("textSize", "1.0")).expect("record");
        record(&d, "emulator-6554", change("appearance", "yes")).expect("record");
        assert_eq!(
            recorded(&d, "emulator-6554").expect("read"),
            vec![change("appearance", "no"), change("textSize", "1.0")]
        );
        forget(&d, "emulator-6554").expect("forget");
        assert!(recorded(&d, "emulator-6554").expect("read").is_empty());
    }
}

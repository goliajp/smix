//! Whether `smix sim boot --cold` and `--window` can do what they say on
//! this device.
//!
//! Only an Android emulator has a Quick Boot snapshot to skip, or a window
//! to show. Anywhere else the flag would change nothing, and saying nothing
//! about that would read as a cold boot, or a window, that happened.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use smix_simctl::registry::DeviceKind;

/// Why the flags given cannot be honoured, or `None` when they can.
pub(crate) fn boot_refusal(
    device: &str,
    kind: DeviceKind,
    running: bool,
    cold: bool,
    no_window: bool,
) -> Option<CliError> {
    let cold = cold
        .then(|| cold_boot_refusal(device, kind, running))
        .flatten();
    let why = cold.or_else(|| {
        no_window
            .then(|| no_window_refusal(device, kind, running))
            .flatten()
    })?;
    Some(match kind {
        // an emulator takes both flags: it is refused for running, which
        // is its state and not its kind
        DeviceKind::Emulator => CliError::said(smix_error::Cause::Device, why),
        DeviceKind::Simulator | DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => {
            CliError::not_for_this_kind(Typed::BootFlag, why)
        }
    })
}

/// Why `--cold` cannot be honoured, or `None` when it can.
pub(crate) fn cold_boot_refusal(device: &str, kind: DeviceKind, running: bool) -> Option<String> {
    match kind {
        DeviceKind::Emulator if running => Some(format!(
            "{device} is already running, so there is no boot to make cold. Stop it \
             first — `smix sim shutdown --device {device}` — then `smix sim boot --device {device} --cold`."
        )),
        DeviceKind::Emulator => None,
        DeviceKind::Simulator => Some(format!(
            "{device} is an iOS simulator, which has no boot snapshot to skip: every \
             `simctl boot` starts it from its data. Boot it without --cold."
        )),
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => Some(format!(
            "{device} is a physical device; smix does not boot phones, so there is \
             nothing for --cold to change."
        )),
    }
}

/// Why `--window` cannot be honoured, or `None` when it can. A simulator
/// `simctl` boots has no window at all, so the flag would change nothing.
pub(crate) fn no_window_refusal(device: &str, kind: DeviceKind, running: bool) -> Option<String> {
    match kind {
        DeviceKind::Emulator if running => Some(format!(
            "{device} is already running, with whatever window it was started with. Stop \
             it first — `smix sim shutdown --device {device}` — then boot it again with the flag."
        )),
        DeviceKind::Emulator => None,
        DeviceKind::Simulator => Some(format!(
            "{device} is an iOS simulator, and --window shows an Android emulator's \
             window: `simctl boot` opens none. Boot it without --window."
        )),
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => Some(format!(
            "{device} is a physical device; smix does not boot phones, so there is \
             no window for a window flag to change."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_window_is_refused_where_it_would_change_nothing() {
        assert_eq!(no_window_refusal("e", DeviceKind::Emulator, false), None);
        // a simulator is refused too: `simctl boot` opens no window, so the
        // flag would change nothing there, and a typed value that changes
        // nothing is said, not dropped
        let why = no_window_refusal("s", DeviceKind::Simulator, false).expect("refused");
        assert!(why.contains("--window"), "{why}");
        assert!(why.contains("iOS simulator"), "{why}");
        let why = no_window_refusal("e", DeviceKind::Emulator, true).expect("refused");
        assert!(why.contains("smix sim shutdown --device e"), "{why}");
        for kind in [DeviceKind::PhysicalIos, DeviceKind::PhysicalAndroid] {
            assert!(no_window_refusal("d", kind, false).is_some(), "{kind:?}");
        }
    }

    #[test]
    fn an_emulator_that_is_off_boots_cold() {
        assert_eq!(cold_boot_refusal("e", DeviceKind::Emulator, false), None);
    }

    #[test]
    fn a_running_emulator_is_told_to_stop_first() {
        let why = cold_boot_refusal("e", DeviceKind::Emulator, true).expect("refused");
        assert!(why.contains("smix sim shutdown --device e"), "{why}");
    }

    #[test]
    fn every_other_kind_is_refused_by_name() {
        for kind in [
            DeviceKind::Simulator,
            DeviceKind::PhysicalIos,
            DeviceKind::PhysicalAndroid,
        ] {
            assert!(cold_boot_refusal("d", kind, false).is_some(), "{kind:?}");
        }
    }
}

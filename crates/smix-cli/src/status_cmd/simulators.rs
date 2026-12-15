//! The simulators' half of `smix status`: which run here, and what is said
//! when simctl gave no list of them.

use smix_simctl::DeviceControlError;
use smix_simctl::registry::{DeviceKind, is_udid};

/// The UDIDs of the simulators that are `booted`, and what is missing when
/// simctl gave no list.
pub(super) fn running(
    booted: Result<Vec<String>, &DeviceControlError>,
) -> (Vec<String>, Option<String>) {
    match booted {
        Ok(on) => (on, None),
        Err(e) => (
            Vec::new(),
            Some(format!(
                "which simulators run here, and the memory they hold, were not read: simctl \
                 could not list them: {e}. One shown as off may be running"
            )),
        ),
    }
}

/// Add `unread` to what `status` could not read, unless it was asked about
/// one device and that is no simulator: a name nothing registered is classed
/// as one, and only a UDID can be.
pub(super) fn say_unread(
    unreadable: &mut Vec<String>,
    unread: Option<String>,
    named: Option<(&str, DeviceKind)>,
) {
    if named.is_none_or(|(id, kind)| kind == DeviceKind::Simulator && is_udid(id)) {
        unreadable.extend(unread);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMULATOR: &str = "00000000-0000-4000-8000-0000000005A1";

    #[test]
    fn simulators_not_read_are_said_only_where_a_simulator_is_asked_about() {
        let cases = [
            (None, true),
            (Some((SIMULATOR, DeviceKind::Simulator)), true),
            (Some((SIMULATOR, DeviceKind::PhysicalIos)), false),
            (Some(("emulator-6554", DeviceKind::Emulator)), false),
            (Some(("R0000000001", DeviceKind::PhysicalAndroid)), false),
            (Some(("a-device-long-gone", DeviceKind::Simulator)), false),
        ];
        assert_eq!(cases.len(), 6);
        for (named, said) in cases {
            let failed = DeviceControlError::ListExited {
                subcommand: "list devices".into(),
                code: Some(1),
                stderr: "no answer".into(),
            };
            let (on, unread) = running(Err(&failed));
            assert!(on.is_empty(), "{on:?}");
            let mut unreadable = Vec::new();
            say_unread(&mut unreadable, unread, named);
            assert_eq!(unreadable.len(), usize::from(said), "{named:?}");
            assert!(
                unreadable.iter().all(|why| why.contains("no answer")),
                "{unreadable:?}"
            );
        }
    }
}

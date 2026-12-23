//! The emulators' half of `smix status`: which run here, and what is said
//! when adb gave no list of them.

use std::collections::BTreeMap;

use super::DeviceRow;
use smix_adb::{AdbDevice, AdbError};
use smix_simctl::registry::{DeviceKind, is_emulator_serial};

/// The serials of the emulators that are on in what adb `listed`, and what
/// is missing when adb gave no list. No other device adb lists is taken.
pub(super) fn running(listed: Result<Vec<AdbDevice>, AdbError>) -> (Vec<String>, Option<String>) {
    match smix_adb::listing::empty_without_adb(listed) {
        Ok(devices) => {
            let on = devices
                .into_iter()
                .filter(|d| d.state == "device" && is_emulator_serial(&d.serial))
                .map(|d| d.serial);
            (on.collect(), None)
        }
        Err(e) => (
            Vec::new(),
            Some(format!(
                "which emulators run here, and the memory they hold, were not read: {e}. One \
                 shown as off may be running"
            )),
        ),
    }
}

/// Mark each emulator of `rows` whose process runs as running, though adb
/// did not list it as ready. One nobody recorded gets no row by this. What
/// is missing for each that could not be told is given back.
pub(super) fn on_by_process(
    rows: &mut BTreeMap<String, DeviceRow>,
    process_on: impl Fn(&str) -> Result<Option<smix_adb::EmulatorProcess>, String>,
) -> Vec<String> {
    let mut unread = Vec::new();
    let off = rows
        .values_mut()
        .filter(|row| !row.running && is_emulator_serial(&row.id));
    for row in off {
        match process_on(&row.id) {
            Ok(process) => row.running = process.is_some(),
            Err(why) => {
                unread.push(format!(
                    "whether {} runs was not read: {why}. It is shown as off",
                    row.id
                ));
            }
        }
    }
    unread
}

/// Add `unread` to what `status` could not read, unless it was asked about
/// one device and that is no emulator.
pub(super) fn say_unread(
    unreadable: &mut Vec<String>,
    unread: impl IntoIterator<Item = String>,
    named: Option<DeviceKind>,
) {
    let about_emulators = named.is_none_or(|kind| match kind {
        DeviceKind::Emulator => true,
        DeviceKind::Simulator | DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => false,
    });
    if about_emulators {
        unreadable.extend(unread);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_resolve::classify_device;
    use smix_simctl::registry::{RegisteredSim, SimRegistry};

    const SIMULATOR: &str = "00000000-0000-4000-8000-0000000005A1";

    /// An emulator whose process could not be looked for is not said to be off
    /// without a word.
    #[test]
    fn a_process_table_that_was_not_read_is_said() {
        let rows = || {
            let row = DeviceRow {
                id: "emulator-6702".into(),
                ..Default::default()
            };
            BTreeMap::from([(row.id.clone(), row)])
        };
        let mut unread = rows();
        let mut second = rows().remove("emulator-6702").expect("the row");
        second.id = "emulator-6704".into();
        unread.insert(second.id.clone(), second);
        let said = on_by_process(&mut unread, |_| Err("no table".into()));
        assert_eq!(said.len(), 2, "each is named: {said:?}");
        let said = said.concat();
        assert!(said.contains("emulator-6704"), "{said}");
        assert!(
            said.contains("emulator-6702") && said.contains("no table"),
            "{said}"
        );
        assert!(!unread["emulator-6702"].running);

        let mut off = rows();
        assert!(on_by_process(&mut off, |_| Ok(None)).is_empty());
        assert!(!off["emulator-6702"].running);
    }

    fn ran_out() -> Result<Vec<AdbDevice>, AdbError> {
        Err(AdbError::TimedOut {
            subcommand: "devices -l".into(),
            serial: None,
            after: smix_adb::bounded::SERVER_BOUND,
        })
    }

    fn adb(serial: &str, state: &str) -> AdbDevice {
        AdbDevice {
            serial: serial.into(),
            state: state.into(),
            product: None,
            model: None,
            device: None,
            transport_id: None,
        }
    }

    fn registry() -> SimRegistry {
        let mut reg = SimRegistry::default();
        for (alias, kind, udid) in [
            ("pixel", DeviceKind::Emulator, "emulator-6554"),
            (
                "iphone",
                DeviceKind::PhysicalIos,
                "00008120-00000000000000E1",
            ),
            ("galaxy", DeviceKind::PhysicalAndroid, "R0000000001"),
            ("ipad", DeviceKind::Simulator, SIMULATOR),
        ] {
            reg.insert(
                alias,
                RegisteredSim {
                    device_name: alias.into(),
                    kind,
                    destructive_opt_in: Default::default(),
                    udid: udid.into(),
                    runtime: String::new(),
                    device_type: String::new(),
                    avd_name: None,
                    locale: None,
                    runner_port: None,
                },
            );
        }
        reg
    }

    #[test]
    fn emulators_not_read_are_said_once_and_only_where_an_emulator_is_asked_about() {
        let reg = registry();
        let cases = [
            (None, true),
            (Some("pixel"), true),
            (Some("emulator-6554"), true),
            // nobody registered this one
            (Some("emulator-6600"), true),
            (Some("ipad"), false),
            (Some(SIMULATOR), false),
            (Some("iphone"), false),
            (Some("00008120-00000000000000E1"), false),
            (Some("galaxy"), false),
            (Some("R0000000001"), false),
            // a phone nobody registered, and a name only a ledger still
            // has: classed as simulators, and no emulator adb would list
            (Some("R9999999999"), false),
            (Some("a-device-long-gone"), false),
        ];
        let mut read = 0;
        for (named, said) in cases {
            let kind = named.map(|id| classify_device(&reg, id));
            let mut unreadable = vec!["a ledger".to_string()];
            let (on, unread) = running(ran_out());
            assert!(on.is_empty(), "{on:?}");
            say_unread(&mut unreadable, unread, kind);
            let emulators: Vec<_> = unreadable
                .iter()
                .filter(|why| why.contains("did not answer in 30 s"))
                .collect();
            assert_eq!(
                emulators.len(),
                usize::from(said),
                "{named:?}: {unreadable:?}"
            );
            assert!(
                emulators.iter().all(|why| why.contains("the memory")),
                "{unreadable:?}"
            );
            assert_eq!(unreadable.len(), 1 + usize::from(said), "{named:?}");
            read += 1;
        }
        assert_eq!(read, 12);
    }

    // `say_unread` is silent about a phone, which is right only while no
    // phone is read as on from this list
    #[test]
    fn nothing_but_an_emulator_that_is_on_is_taken_from_adb() {
        let listed = vec![
            adb("R0000000001", "device"),
            adb("emulator-6554", "device"),
            adb("emulator-6556", "offline"),
            adb("192.0.2.1:6555", "device"),
        ];
        assert_eq!(running(Ok(listed)), (vec!["emulator-6554".into()], None));
        // a machine with no adb runs none
        assert_eq!(running(Err(AdbError::BinaryNotFound)), (Vec::new(), None));
    }
}

//! The devices running now, for a cleanup that acts only on a device that
//! runs and for the look it takes afterwards.

use smix_simctl::registry::{DeviceKind, SimRegistry};

/// What the lists say of one device.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Runs {
    Yes,
    No,
    /// In neither list by its kind — a physical one, or none that is
    /// known — with the sentence that says why: nothing was read of it,
    /// and nothing is done to it.
    NotAsked(Option<DeviceKind>, String),
}

/// The kind the registry has `id` under; for a device nobody registered,
/// the kind of the tool that names devices that way, when one does.
fn kind_known(registry: &SimRegistry, id: &str) -> Option<DeviceKind> {
    if let Some(recorded) = registry.lookup(id) {
        return Some(recorded.kind);
    }
    if smix_simctl::registry::is_emulator_serial(id) {
        return Some(DeviceKind::Emulator);
    }
    smix_simctl::registry::is_udid(id).then_some(DeviceKind::Simulator)
}

/// The simulators simctl calls booted and the emulators adb calls ready,
/// each list kept apart with the reason when it could not be read.
pub(crate) struct Running {
    registry: SimRegistry,
    simulators: Result<Vec<String>, String>,
    emulators: Result<Vec<String>, String>,
}

impl Running {
    pub(crate) async fn listed() -> Self {
        let simulators = smix_simctl::devices::list_blocking()
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "Booted")
                    .map(|d| d.udid)
                    .collect()
            })
            .map_err(|e| format!("simctl could not list the simulators: {e}"));
        let emulators = smix_adb::AdbClient::new()
            .devices()
            .await
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "device")
                    .map(|d| d.serial)
                    .collect()
            })
            .map_err(|e| format!("adb could not list its devices: {e}"));
        Self {
            registry: crate::load_registry().registry,
            simulators,
            emulators,
        }
    }

    /// The kind `id` is known as, when anything says.
    pub(crate) fn kind(&self, id: &str) -> Option<DeviceKind> {
        kind_known(&self.registry, id)
    }

    /// [`Self::has`] as a yes or no, for a caller that only counts.
    pub(crate) fn runs(&self, id: &str) -> Result<bool, String> {
        Ok(self.has(id)? == Runs::Yes)
    }

    /// Whether `id` is running, asked of the list its kind of device is
    /// in. A list that could not be read answers for none of its devices;
    /// a physical device is in neither list and is not asked about.
    pub(crate) fn has(&self, id: &str) -> Result<Runs, String> {
        let list = match kind_known(&self.registry, id) {
            Some(DeviceKind::Simulator) => &self.simulators,
            Some(DeviceKind::Emulator) => &self.emulators,
            Some(kind @ (DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid)) => {
                return Ok(Runs::NotAsked(
                    Some(kind),
                    format!(
                        "{id} is registered as a physical device, and a cleanup reaches no phone: \
                     whether it is on was not read"
                    ),
                ));
            }
            None => {
                return Ok(Runs::NotAsked(
                    None,
                    format!(
                        "nothing on this machine says what kind of device {id} is — it is not \
                     registered, and neither simctl nor adb names a device that way: whether \
                     it runs was not read"
                    ),
                ));
            }
        };
        match list {
            Ok(ids) if ids.iter().any(|running| running == id) => Ok(Runs::Yes),
            Ok(_) => Ok(Runs::No),
            Err(why) => Err(format!("whether {id} is running was not read: {why}")),
        }
    }

    /// `would`, what was judged of `id` as if it ran, for the device as it
    /// is: nothing holds of one that is off. Whether it runs is asked
    /// only when something would hold, so a list that could not be read
    /// fails the devices it matters for and no others.
    pub(crate) fn if_running<T>(
        &self,
        id: &str,
        would: Result<Option<T>, String>,
    ) -> Result<Option<T>, String> {
        match would {
            Ok(None) => Ok(None),
            Ok(Some(held)) => Ok(self.runs(id)?.then_some(held)),
            Err(why) if self.runs(id)? => Err(why),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::RegisteredSim;

    const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-444444444444";
    const PHONE: &str = "MADEUPSERIAL07";
    const UNKNOWN: &str = "00000000-MADEUPMADEUP0000";

    fn registered(kind: DeviceKind, id: &str) -> SimRegistry {
        let mut registry = SimRegistry::default();
        let sim: RegisteredSim = serde_json::from_value(serde_json::json!({
            "deviceName": "made up", "kind": kind, "udid": id, "runtime": "", "deviceType": "",
        }))
        .expect("a registry row");
        registry.insert("made-up", sim);
        registry
    }

    fn simctl_unread(registry: SimRegistry) -> Running {
        Running {
            registry,
            simulators: Err("simctl could not list the simulators: xcrun exited 1".into()),
            emulators: Ok(vec!["emulator-5998".into(), PHONE.into()]),
        }
    }

    #[test]
    fn a_list_that_was_not_read_answers_for_none_of_its_devices() {
        let running = simctl_unread(SimRegistry::default());
        assert_eq!(running.has("emulator-5998"), Ok(Runs::Yes));
        assert_eq!(running.has("emulator-5996"), Ok(Runs::No));
        let unread = running
            .has(SIMULATOR)
            .expect_err("simctl's list was not read");
        assert!(
            unread.contains(SIMULATOR) && unread.contains("simctl could not list"),
            "{unread}"
        );
    }

    /// The registry says which list a device is in. A phone is in neither,
    /// whatever adb lists and whatever simctl could not: it is not asked
    /// about, and that is said, not failed.
    #[test]
    fn a_device_is_asked_of_the_list_its_registered_kind_is_in() {
        let mut said = 0;
        for kind in [DeviceKind::PhysicalAndroid, DeviceKind::PhysicalIos] {
            let running = simctl_unread(registered(kind, PHONE));
            match running.has(PHONE) {
                Ok(Runs::NotAsked(of, why)) => {
                    assert_eq!(of, Some(kind));
                    assert!(
                        why.contains(PHONE)
                            && why.contains("physical device")
                            && why.contains("was not read"),
                        "{why}"
                    );
                    said += 1;
                }
                other => panic!("{kind:?}: a phone was asked about: {other:?}"),
            }
            assert_eq!(running.runs(PHONE), Ok(false));
            assert_eq!(running.if_running(PHONE, Ok(Some(90))), Ok(None));
        }
        assert_eq!(said, 2);

        // registered as an emulator under a serial of no emulator's shape
        let running = simctl_unread(registered(DeviceKind::Emulator, PHONE));
        assert_eq!(running.has(PHONE), Ok(Runs::Yes));
        // registered as a simulator under an id of no simulator's shape
        let running = simctl_unread(registered(DeviceKind::Simulator, PHONE));
        let unread = running.has(PHONE).expect_err("simctl's list was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");

        let running = simctl_unread(SimRegistry::default());
        match running.has(UNKNOWN) {
            Ok(Runs::NotAsked(None, why)) => assert!(
                why.contains(UNKNOWN) && why.contains("what kind of device"),
                "{why}"
            ),
            other => panic!("a device of no known kind was asked about: {other:?}"),
        }
    }

    #[test]
    fn whether_a_device_runs_is_asked_only_when_something_would_hold_of_it() {
        let running = simctl_unread(SimRegistry::default());
        // nothing would hold: the list that was not read is not asked
        assert_eq!(running.if_running::<u64>(SIMULATOR, Ok(None)), Ok(None));
        let unread = running
            .if_running(SIMULATOR, Ok(Some(90)))
            .expect_err("it would be reclaimed if it ran, and that was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");
        let unread = running
            .if_running::<u64>(SIMULATOR, Err("its holder could not be read".into()))
            .expect_err("whether it runs was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");
        assert_eq!(
            running.if_running("emulator-5998", Ok(Some(90))),
            Ok(Some(90))
        );
        assert_eq!(running.if_running("emulator-5996", Ok(Some(90))), Ok(None));
        let off = running.if_running::<u64>("emulator-5996", Err("unreadable".into()));
        assert_eq!(off, Ok(None));
        let on = running.if_running::<u64>("emulator-5998", Err("unreadable".into()));
        assert_eq!(on, Err("unreadable".into()));
    }
}

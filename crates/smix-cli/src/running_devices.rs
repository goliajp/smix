//! The devices running now, for a cleanup that acts only on a device that
//! runs and for the look it takes afterwards.

use smix_adb::AdbError;
use smix_error::Cause;
use smix_simctl::DeviceControlError;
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

/// A list of running devices that could not be read, with the tool's error.
#[derive(Debug)]
pub(crate) enum ListUnread {
    Simulators(DeviceControlError),
    Emulators(AdbError),
}

impl std::fmt::Display for ListUnread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ListUnread::Simulators(e) => write!(f, "simctl could not list the simulators: {e}"),
            ListUnread::Emulators(e) => write!(f, "adb could not list its devices: {e}"),
        }
    }
}

/// Whether a device runs, not read because its list was not.
#[derive(Debug)]
pub(crate) struct NotRead<'a> {
    id: String,
    list: &'a ListUnread,
}

impl std::fmt::Display for NotRead<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "whether {} is running was not read: {}",
            self.id, self.list
        )
    }
}

impl NotRead<'_> {
    /// Whose failure it is, as the tool's error says; nothing where the
    /// tool exited in failure and only its words say why.
    pub(crate) fn party(&self) -> Option<Cause> {
        match self.list {
            // the list's reader gives simctl exiting in failure, with its
            // words, the type of an answer it could not parse: the two are
            // not apart in the type, and the first is simctl's words only
            ListUnread::Simulators(DeviceControlError::Malformed { .. }) => None,
            ListUnread::Simulators(e) => crate::error::party(crate::error::simctl_cause(e)),
            ListUnread::Emulators(e) => crate::error::adb_whose(e),
        }
    }
}

/// Why [`Running::if_running`] did not answer: what was judged of the
/// device failed, or whether it runs was not read.
#[derive(Debug)]
pub(crate) enum IfRunning<'a, E> {
    Would(E),
    NotRead(NotRead<'a>),
}

impl<E: std::fmt::Display> std::fmt::Display for IfRunning<'_, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IfRunning::Would(e) => write!(f, "{e}"),
            IfRunning::NotRead(e) => write!(f, "{e}"),
        }
    }
}

/// The simulators simctl calls booted and the emulators adb calls ready,
/// each list kept apart with the reason when it could not be read.
pub(crate) struct Running {
    registry: SimRegistry,
    simulators: Result<Vec<String>, ListUnread>,
    emulators: Result<Vec<String>, ListUnread>,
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
            .map_err(ListUnread::Simulators);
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
            .map_err(ListUnread::Emulators);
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
    pub(crate) fn runs(&self, id: &str) -> Result<bool, NotRead<'_>> {
        Ok(self.has(id)? == Runs::Yes)
    }

    /// Whether `id` is running, asked of the list its kind of device is
    /// in. A list that could not be read answers for none of its devices;
    /// a physical device is in neither list and is not asked about.
    pub(crate) fn has(&self, id: &str) -> Result<Runs, NotRead<'_>> {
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
            Err(list) => Err(NotRead {
                id: id.to_string(),
                list,
            }),
        }
    }

    /// `would`, what was judged of `id` as if it ran, for the device as it
    /// is: nothing holds of one that is off. Whether it runs is asked
    /// only when something would hold, so a list that could not be read
    /// fails the devices it matters for and no others.
    pub(crate) fn if_running<T, E>(
        &self,
        id: &str,
        would: Result<Option<T>, E>,
    ) -> Result<Option<T>, IfRunning<'_, E>> {
        let runs = |id| self.runs(id).map_err(IfRunning::NotRead);
        match would {
            Ok(None) => Ok(None),
            Ok(Some(held)) => Ok(runs(id)?.then_some(held)),
            Err(why) if runs(id)? => Err(IfRunning::Would(why)),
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

    /// The answer with what failed in words, for comparing.
    fn worded<T, E: std::fmt::Display>(r: Result<T, E>) -> Result<T, String> {
        r.map_err(|e| e.to_string())
    }

    fn simctl_unread(registry: SimRegistry) -> Running {
        Running {
            registry,
            simulators: Err(ListUnread::Simulators(DeviceControlError::Spawn(
                std::io::Error::other("xcrun exited 1"),
            ))),
            emulators: Ok(vec!["emulator-5998".into(), PHONE.into()]),
        }
    }

    #[test]
    fn a_list_that_was_not_read_answers_for_none_of_its_devices() {
        let running = simctl_unread(SimRegistry::default());
        assert_eq!(worded(running.has("emulator-5998")), Ok(Runs::Yes));
        assert_eq!(worded(running.has("emulator-5996")), Ok(Runs::No));
        let unread = worded(running.has(SIMULATOR)).expect_err("simctl's list was not read");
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
            assert_eq!(worded(running.runs(PHONE)), Ok(false));
            assert_eq!(
                worded(running.if_running::<_, String>(PHONE, Ok(Some(90)))),
                Ok(None)
            );
        }
        assert_eq!(said, 2);

        // registered as an emulator under a serial of no emulator's shape
        let running = simctl_unread(registered(DeviceKind::Emulator, PHONE));
        assert_eq!(worded(running.has(PHONE)), Ok(Runs::Yes));
        // registered as a simulator under an id of no simulator's shape
        let running = simctl_unread(registered(DeviceKind::Simulator, PHONE));
        let unread = worded(running.has(PHONE)).expect_err("simctl's list was not read");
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
        let none = running.if_running::<u64, String>(SIMULATOR, Ok(None));
        assert_eq!(worded(none), Ok(None));
        let unread = worded(running.if_running::<_, String>(SIMULATOR, Ok(Some(90))))
            .expect_err("it would be reclaimed if it ran, and that was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");
        let unread = running
            .if_running::<u64, String>(SIMULATOR, Err("its holder could not be read".into()));
        assert!(
            matches!(&unread, Err(IfRunning::NotRead(e)) if e.party() == Some(Cause::Host)),
            "whether it runs was not read, and simctl that did not start is the host's: {unread:?}"
        );
        let unlisted = |e: DeviceControlError| Running {
            registry: SimRegistry::default(),
            simulators: Err(ListUnread::Simulators(e)),
            emulators: Ok(Vec::new()),
        };
        let refused = unlisted(DeviceControlError::ListExited {
            subcommand: "list devices".into(),
            code: Some(3),
            stderr: "simctl: the device list is not available".into(),
        });
        let unread = refused.has(SIMULATOR);
        assert!(
            matches!(&unread, Err(e) if e.party().is_none()),
            "simctl exiting in failure says only its own words: {unread:?}"
        );
        let unparsed = unlisted(DeviceControlError::Malformed {
            subcommand: "list devices".into(),
            detail: "expected value at line 1 column 1".into(),
        });
        let unread = unparsed.has(SIMULATOR);
        assert!(
            matches!(&unread, Err(e) if e.party() == Some(Cause::Smix)),
            "a list simctl gave that smix could not read is smix's: {unread:?}"
        );
        let on = running.if_running::<_, String>("emulator-5998", Ok(Some(90)));
        assert_eq!(worded(on), Ok(Some(90)));
        let off = running.if_running::<_, String>("emulator-5996", Ok(Some(90)));
        assert_eq!(worded(off), Ok(None));
        let off = running.if_running::<u64, _>("emulator-5996", Err("unreadable".to_string()));
        assert_eq!(worded(off), Ok(None));
        let on = running.if_running::<u64, _>("emulator-5998", Err("unreadable".to_string()));
        assert!(matches!(on, Err(IfRunning::Would(w)) if w == "unreadable"));
    }
}

//! The devices running now, for a cleanup that acts only on a device that
//! runs and for the look it takes afterwards.

use smix_adb::AdbError;
use smix_error::Cause;
use smix_simctl::DeviceControlError;
use smix_simctl::registry::{DeviceKind, SimRegistry};
use std::sync::OnceLock;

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
pub(crate) fn kind_known(registry: &SimRegistry, id: &str) -> Option<DeviceKind> {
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
    /// adb does not list the emulator, and whether its process runs was not
    /// read; the sentence.
    Process(String),
}

impl<E: std::fmt::Display> std::fmt::Display for IfRunning<'_, E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IfRunning::Would(e) => write!(f, "{e}"),
            IfRunning::NotRead(e) => write!(f, "{e}"),
            IfRunning::Process(e) => f.write_str(e),
        }
    }
}

/// The simulators simctl calls booted and the emulators adb calls ready,
/// each list kept apart with the reason when it could not be read. simctl
/// is asked the first time a simulator is asked about, and never when none is.
pub(crate) struct Running {
    registry: SimRegistry,
    simulators: OnceLock<Result<Vec<String>, ListUnread>>,
    emulators: Result<Vec<String>, ListUnread>,
    /// Those adb lists as anything but ready: coming up, or not answering.
    not_ready: Vec<String>,
    /// The emulator process on a serial's port, whatever adb lists.
    process_on: fn(&str) -> Result<Option<smix_adb::EmulatorProcess>, String>,
}

impl Running {
    /// Nothing registered and nothing listed, with `process_on` for what the
    /// process table says.
    #[cfg(test)]
    pub(crate) fn nothing_listed(
        process_on: fn(&str) -> Result<Option<smix_adb::EmulatorProcess>, String>,
    ) -> Self {
        Running {
            registry: SimRegistry::default(),
            simulators: Ok(Vec::new()).into(),
            emulators: Ok(Vec::new()),
            not_ready: Vec::new(),
            process_on,
        }
    }

    pub(crate) async fn listed() -> Self {
        let mut not_ready = Vec::new();
        let emulators = smix_adb::AdbClient::new()
            .devices()
            .await
            .map(|devices| {
                let (ready, others): (Vec<_>, Vec<_>) =
                    devices.into_iter().partition(|d| d.state == "device");
                not_ready = others.into_iter().map(|d| d.serial).collect();
                ready.into_iter().map(|d| d.serial).collect()
            })
            .map_err(ListUnread::Emulators);
        Self {
            registry: crate::load_registry().registry,
            simulators: OnceLock::new(),
            emulators,
            not_ready,
            process_on: smix_adb::process_on,
        }
    }

    /// The process of the emulator on `serial`, which adb can stop listing
    /// while it runs.
    ///
    /// # Errors
    ///
    /// Whether it runs was not read; the sentence, naming it.
    pub(crate) fn process(
        &self,
        serial: &str,
    ) -> Result<Option<smix_adb::EmulatorProcess>, String> {
        (self.process_on)(serial)
            .map_err(|why| format!("whether {serial} is running was not read: {why}"))
    }

    /// Whether adb lists `serial` and does not call it ready.
    pub(crate) fn lists_as_not_ready(&self, serial: &str) -> bool {
        self.not_ready.iter().any(|listed| listed == serial)
    }

    fn simulators(&self) -> &Result<Vec<String>, ListUnread> {
        self.simulators.get_or_init(|| {
            smix_simctl::devices::list_blocking()
                .map(|devices| {
                    devices
                        .into_iter()
                        .filter(|d| d.state == "Booted")
                        .map(|d| d.udid)
                        .collect()
                })
                .map_err(ListUnread::Simulators)
        })
    }

    /// Why adb gave no list; a machine with no adb runs no emulator.
    pub(crate) fn emulators_unread(&self) -> Option<&AdbError> {
        match &self.emulators {
            Err(ListUnread::Emulators(e)) => Some(e).filter(|e| !e.is_absent()),
            Err(ListUnread::Simulators(_)) | Ok(_) => None,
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
            Some(DeviceKind::Simulator) => self.simulators(),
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
        let runs = |id: &str| {
            let listed = self.runs(id).map_err(IfRunning::NotRead)?;
            if listed || self.kind(id) != Some(DeviceKind::Emulator) {
                return Ok(listed);
            }
            // adb can stop listing one that runs
            let process = self.process(id).map_err(IfRunning::Process)?;
            Ok(process.is_some())
        };
        match would {
            Ok(None) => Ok(None),
            Ok(Some(held)) => Ok(runs(id)?.then_some(held)),
            Err(why) if runs(id)? => Err(IfRunning::Would(why)),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests;

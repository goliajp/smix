//! One look at the host: the registry, the ledgers, and what simctl and
//! adb list — each read at most once, and only when an answer needs it.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use smix_adb::{EmulatorProcess, ListedDevice};
use smix_lease::store::LeaseDir;
use smix_simctl::registry::{self, DeviceKind, EmulatorAddress, MergedRegistry, SimRegistry};
use smix_simctl::{DeviceControlError, SimctlDevice};

/// Where a [`Host`] reads what is running. The system's tools in use; a
/// test's own lists in tests.
pub trait Sources: Sync {
    /// What simctl lists, or why it could not be asked.
    ///
    /// # Errors
    ///
    /// What stopped simctl, as [`smix_simctl::devices::list_blocking`] says.
    fn simulators(&self) -> Result<Vec<SimctlDevice>, DeviceControlError>;
    /// The serials adb lists as ready (`device`), or `None` when adb could
    /// not be asked.
    fn adb_serials(&self) -> Option<Vec<String>>;
    /// Running emulators as `(serial, AVD)`. Asking costs one console
    /// round trip per emulator, so it is asked only for an emulator alias.
    fn live_emulators(&self) -> Vec<(String, String)>;
    /// Every emulator adb lists, in whatever state it gives, or `None`
    /// when adb could not be asked. Asked only for an emulator alias whose
    /// AVD is not among the running ones.
    fn listed_emulators(&self) -> Option<Vec<smix_adb::ListedDevice>>;
    /// Every emulator process on this machine, asked when
    /// [`Self::listed_emulators`] is.
    fn emulator_processes(&self) -> Vec<smix_adb::EmulatorProcess>;
    /// Is the recorded process still the one at its pid?
    ///
    /// # Errors
    ///
    /// The process table could not answer.
    fn probe(
        &self,
        recorded: &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable> {
        smix_lease::holder::probe_checked(recorded)
    }
}

/// [`Sources`] read from `xcrun simctl` and `adb` on this machine.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemSources;

impl Sources for SystemSources {
    fn simulators(&self) -> Result<Vec<SimctlDevice>, DeviceControlError> {
        let _span = smix_timing::span("host: simctl list devices");
        smix_simctl::devices::list_blocking()
    }

    fn adb_serials(&self) -> Option<Vec<String>> {
        let _span = smix_timing::span("host: adb devices");
        smix_adb::ready_serials()
    }

    fn live_emulators(&self) -> Vec<(String, String)> {
        smix_adb::AdbClient::new().live_emulators()
    }

    fn listed_emulators(&self) -> Option<Vec<smix_adb::ListedDevice>> {
        smix_adb::AdbClient::new().listed_emulators()
    }

    fn emulator_processes(&self) -> Vec<smix_adb::EmulatorProcess> {
        smix_adb::emulator_processes()
    }
}

/// One command's view of the host.
pub struct Host<S: Sources = SystemSources> {
    view: MergedRegistry,
    leases: Option<LeaseDir>,
    src: S,
    simulators: OnceLock<Result<Vec<SimctlDevice>, DeviceControlError>>,
    adb: OnceLock<Option<Vec<String>>>,
    live: OnceLock<Vec<(String, String)>>,
    here: OnceLock<(Option<Vec<ListedDevice>>, Vec<EmulatorProcess>)>,
}

impl Host<SystemSources> {
    /// The host as a command started in `cwd` sees it: this machine's
    /// registry merged with the checkout's, this machine's ledgers, and
    /// the system's simctl and adb.
    #[must_use]
    pub fn open(cwd: &Path) -> Self {
        let _span = smix_timing::span("host: registry");
        Self::with(
            SimRegistry::open_all(cwd),
            LeaseDir::machine(),
            SystemSources,
        )
    }
}

impl<S: Sources> Host<S> {
    /// A host from parts: a registry, where the ledgers are (if anywhere),
    /// and where running devices are read from.
    #[must_use]
    pub fn with(view: MergedRegistry, leases: Option<LeaseDir>, src: S) -> Self {
        Self {
            view,
            leases,
            src,
            simulators: OnceLock::new(),
            adb: OnceLock::new(),
            live: OnceLock::new(),
            here: OnceLock::new(),
        }
    }

    /// The registry this host was opened with.
    #[must_use]
    pub fn registry(&self) -> &MergedRegistry {
        &self.view
    }

    /// The registry entry `device` names, by alias, device name or
    /// identifier.
    #[must_use]
    pub fn registered(&self, device: &str) -> Option<&registry::RegisteredSim> {
        self.view.registry.lookup(device)
    }

    pub(crate) fn probe(
        &self,
        recorded: &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable> {
        self.src.probe(recorded)
    }

    /// Where this machine keeps device ledgers, if it has a place.
    #[must_use]
    pub fn leases(&self) -> Option<&LeaseDir> {
        self.leases.as_ref()
    }

    /// What simctl listed, or why it could not be asked.
    ///
    /// # Errors
    ///
    /// What stopped simctl, the first time it was asked.
    pub fn simulators(&self) -> Result<&[SimctlDevice], &DeviceControlError> {
        self.simulators
            .get_or_init(|| self.src.simulators())
            .as_deref()
    }

    /// UDIDs of the simulators booted at the look, upper-cased; empty when
    /// simctl could not be asked.
    pub fn booted(&self) -> Vec<String> {
        self.simulators()
            .map(|ds| {
                ds.iter()
                    .filter(|d| d.state == "Booted")
                    .map(|d| d.udid.to_ascii_uppercase())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Serials adb listed as ready, or `None` when adb could not be asked.
    pub fn adb_serials(&self) -> Option<&[String]> {
        self.adb.get_or_init(|| self.src.adb_serials()).as_deref()
    }

    /// Running emulators as `(serial, AVD)`.
    pub fn live_emulators(&self) -> &[(String, String)] {
        self.live.get_or_init(|| self.src.live_emulators())
    }

    /// Whether simctl lists a simulator with this UDID. A machine with no
    /// simctl answers no: there are no simulators there to be one of.
    pub fn simctl_knows(&self, udid: &str) -> bool {
        self.simulators()
            .is_ok_and(|s| s.iter().any(|r| r.udid.eq_ignore_ascii_case(udid)))
    }

    /// Whether adb lists this serial as ready. Serials match verbatim.
    pub fn adb_knows(&self, serial: &str) -> bool {
        self.adb_serials()
            .is_some_and(|s| s.iter().any(|x| x == serial))
    }

    /// Every emulator adb lists, in any state (`None` when adb could not
    /// be asked), and every emulator process.
    pub(crate) fn emulators_here(&self) -> (Option<&[ListedDevice]>, &[EmulatorProcess]) {
        let (listed, processes) = self
            .here
            .get_or_init(|| (self.src.listed_emulators(), self.src.emulator_processes()));
        (listed.as_deref(), processes)
    }

    /// What kind of device a name is, when anything says: the registry,
    /// else the platform itself — an emulator serial adb lists, or a UDID
    /// simctl lists. `None` when nothing does.
    pub fn kind_of(&self, device: &str) -> Option<DeviceKind> {
        if let Some(sim) = self.registered(device) {
            return Some(sim.kind);
        }
        if registry::is_emulator_serial(device) && self.adb_knows(device) {
            return Some(DeviceKind::Emulator);
        }
        let udid = device.to_ascii_uppercase();
        (registry::is_udid(&udid) && self.simctl_knows(&udid)).then_some(DeviceKind::Simulator)
    }

    /// The names `device` goes by without asking adb: as written,
    /// upper-cased (a UDID), and through the registry its UDID — for an
    /// emulator, the serial it was registered on — and device name.
    ///
    /// [`Self::names`] adds the serial a running emulator has now, which
    /// can differ only for an emulator that took another port; it matters
    /// only against a name that is itself an emulator serial.
    pub fn recorded_names(&self, device: &str) -> BTreeSet<String> {
        let mut ids = BTreeSet::from([device.to_string(), device.to_ascii_uppercase()]);
        if let Some(sim) = self.registered(device) {
            ids.insert(sim.udid.clone());
            ids.insert(sim.udid.to_ascii_uppercase());
            ids.insert(sim.device_name.clone());
        }
        ids
    }

    /// Every name `device` is known by: [`Self::recorded_names`], and for
    /// an emulator that is running, the serial it runs as.
    pub fn names(&self, device: &str) -> BTreeSet<String> {
        let mut ids = self.recorded_names(device);
        if let Some(sim) = self.registered(device)
            && sim.kind == DeviceKind::Emulator
            && let EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } =
                self.emulator_address(sim)
        {
            ids.insert(serial);
        }
        ids
    }

    /// The names to match a scope's devices against, for a command that
    /// acts on `devices`.
    pub fn scope_names<'d>(&self, devices: impl IntoIterator<Item = &'d str>) -> ScopeNames<'_, S> {
        let targets: BTreeSet<String> = devices.into_iter().flat_map(|d| self.names(d)).collect();
        let live = targets.iter().any(|t| registry::is_emulator_serial(t));
        ScopeNames {
            host: self,
            targets,
            live,
        }
    }
}

/// A command's devices, by every name they go by, and how to name a
/// scope's devices to compare with them.
pub struct ScopeNames<'h, S: Sources> {
    host: &'h Host<S>,
    /// Every name the command's devices go by.
    pub targets: BTreeSet<String>,
    live: bool,
}

impl<S: Sources> ScopeNames<'_, S> {
    /// The names a scope's device goes by, as far as matching the targets
    /// needs: the serial a running emulator has now is asked of adb only
    /// when a target is an emulator serial, since nothing else could
    /// equal it.
    pub fn of(&self, member: &str) -> BTreeSet<String> {
        if self.live {
            self.host.names(member)
        } else {
            self.host.recorded_names(member)
        }
    }
}

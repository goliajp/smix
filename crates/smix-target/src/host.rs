//! One look at the host: the registry, the ledgers, and what simctl and
//! adb list — each read at most once, and only when an answer needs it.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::Path;

use smix_lease::store::LeaseDir;
use smix_simctl::registry::{self, DeviceKind, EmulatorAddress, MergedRegistry, SimRegistry};

/// A simulator as simctl lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimRow {
    /// Its UDID, upper-cased.
    pub udid: String,
    /// Whether it was booted at the look.
    pub booted: bool,
    /// Its device type identifier.
    pub device_type: String,
}

/// Where a [`Host`] reads what is running. The system's tools in use; a
/// test's own lists in tests.
pub trait Sources {
    /// What simctl lists, or `None` when it could not be asked.
    fn simulators(&self) -> Option<Vec<SimRow>>;
    /// The serials adb lists as ready (`device`), or `None` when adb could
    /// not be asked.
    fn adb_serials(&self) -> Option<Vec<String>>;
    /// Running emulators as `(serial, AVD)`. Asking costs one console
    /// round trip per emulator, so it is asked only for an emulator alias.
    fn live_emulators(&self) -> Vec<(String, String)>;
}

/// [`Sources`] read from `xcrun simctl` and `adb` on this machine.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemSources;

impl Sources for SystemSources {
    fn simulators(&self) -> Option<Vec<SimRow>> {
        let _span = smix_timing::span("host: simctl list devices");
        let devices = smix_simctl::devices::list_blocking().ok()?;
        Some(
            devices
                .into_iter()
                .map(|d| SimRow {
                    udid: d.udid.to_ascii_uppercase(),
                    booted: d.state == "Booted",
                    device_type: d.device_type_identifier,
                })
                .collect(),
        )
    }

    fn adb_serials(&self) -> Option<Vec<String>> {
        let _span = smix_timing::span("host: adb devices");
        let mut adb = smix_adb::std_command().ok()?;
        let out = adb.arg("devices").output().ok()?;
        if !out.status.success() {
            return None;
        }
        let listed = smix_adb::parse_devices_stdout(&String::from_utf8_lossy(&out.stdout)).ok()?;
        Some(
            listed
                .into_iter()
                .filter(|d| d.state == "device")
                .map(|d| d.serial)
                .collect(),
        )
    }

    fn live_emulators(&self) -> Vec<(String, String)> {
        smix_adb::AdbClient::new().live_emulators()
    }
}

/// One command's view of the host.
pub struct Host<S: Sources = SystemSources> {
    view: MergedRegistry,
    leases: Option<LeaseDir>,
    src: S,
    simulators: OnceCell<Option<Vec<SimRow>>>,
    adb: OnceCell<Option<Vec<String>>>,
    live: OnceCell<Vec<(String, String)>>,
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
            simulators: OnceCell::new(),
            adb: OnceCell::new(),
            live: OnceCell::new(),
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

    /// Where this machine keeps device ledgers, if it has a place.
    #[must_use]
    pub fn leases(&self) -> Option<&LeaseDir> {
        self.leases.as_ref()
    }

    /// What simctl listed, or `None` when it could not be asked.
    pub fn simulators(&self) -> Option<&[SimRow]> {
        self.simulators
            .get_or_init(|| self.src.simulators())
            .as_deref()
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
            .is_some_and(|s| s.iter().any(|r| r.udid.eq_ignore_ascii_case(udid)))
    }

    /// Whether adb lists this serial as ready. Serials match verbatim.
    pub fn adb_knows(&self, serial: &str) -> bool {
        self.adb_serials()
            .is_some_and(|s| s.iter().any(|x| x == serial))
    }

    /// Where the emulator `sim` is running, read against one look at adb.
    pub fn emulator_address(&self, sim: &registry::RegisteredSim) -> EmulatorAddress {
        registry::emulator_address(sim.avd_name(), &sim.udid, self.live_emulators())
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

    /// Every name `device` is known by: as written, upper-cased (a UDID),
    /// and through the registry its UDID, device name and — for an
    /// emulator that is running — the serial it runs as.
    pub fn names(&self, device: &str) -> BTreeSet<String> {
        let mut ids = BTreeSet::from([device.to_string(), device.to_ascii_uppercase()]);
        if let Some(sim) = self.registered(device) {
            ids.insert(sim.udid.clone());
            ids.insert(sim.udid.to_ascii_uppercase());
            ids.insert(sim.device_name.clone());
            if sim.kind == DeviceKind::Emulator
                && let EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } =
                    self.emulator_address(sim)
            {
                ids.insert(serial);
            }
        }
        ids
    }
}

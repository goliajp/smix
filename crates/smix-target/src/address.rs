//! Whether a name may be addressed, and which device it is.

use smix_lease::{DeviceClass, Known, NotAddressable};
use smix_simctl::registry::{self, DeviceKind, EmulatorAddress, RegisteredSim, RegistryError};

use crate::host::{Host, Sources};

/// A device a command may address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addressed {
    /// The identifier its platform addresses it by: a UDID (upper-cased),
    /// or an adb serial (verbatim).
    pub id: String,
    /// The alias the name matched, when it matched one.
    pub alias: Option<String>,
    /// What kind of device it is.
    pub kind: DeviceKind,
    /// For an emulator alias running on another slot than it was
    /// registered on, the serial it was registered with.
    pub moved_from: Option<String>,
}

/// The ledger operation that prevented resolution of a runner port.
#[derive(Debug, thiserror::Error)]
pub enum PortReadError {
    /// The stored lease could not be decoded or read.
    #[error(transparent)]
    Lease(#[from] smix_lease::store::LeaseError),
    /// The lease names a runner whose process could not be inspected.
    #[error("whether the runner pid {pid} still runs: {source}")]
    Process {
        /// The pid recorded for the runner.
        pid: u32,
        /// The port recorded for the runner.
        port: u16,
        /// The operating system's process-table failure.
        source: smix_lease::procinfo::ProcUnreadable,
    },
}

/// Why a name does not lead to a device a command may drive, or its
/// runner's port or platform cannot be told.
#[derive(Debug, thiserror::Error)]
pub enum TargetError {
    /// An explicit ownership check could not identify the runner port.
    #[error("{endpoint} carries no port, so there is nothing to ask who it reaches")]
    MissingPort {
        /// The configured runner endpoint.
        endpoint: String,
    },
    /// The ownership authority found a different or ambiguous device.
    #[error("{reason}")]
    PortOwner {
        /// The port that was checked.
        port: u16,
        /// The device the caller intended to drive, if supplied.
        device: Option<String>,
        /// The observations used to refuse the request.
        authority: crate::port_owner::Authority,
        /// The verdict's diagnostic.
        reason: String,
    },
    /// The device's ledger, or the runner it records, could not be read,
    /// so which port its runner is on is unknown.
    #[error(
        "which port the runner on {device} is on could not be read from its ledger \
         ({ledger}): {}. Check it with `smix status --device {device}` or `cat {ledger}`, or pass \
         --runner-port",
        source.to_string().trim_end_matches('.')
    )]
    PortUnreadable {
        /// The device as named.
        device: String,
        /// Its ledger's path.
        ledger: String,
        /// What could not be read.
        source: PortReadError,
    },
    /// The platform cannot be told.
    #[error(transparent)]
    NoPlatform(#[from] crate::NoPlatform),
    /// `SMIX_RUNNER_PORT` is set to something that is not a port.
    #[error(transparent)]
    BadEnvPort(#[from] crate::BadEnvPort),
    /// The registry could not answer, or two books disagree about the name.
    #[error(transparent)]
    Registry(#[from] RegistryError),
    /// Nothing registered the name and no platform claims it.
    #[error("{unknown}\nIf {device} is a phone attached here: {refusal}")]
    Unknown {
        /// The name as given.
        device: String,
        /// The registry's answer, listing the names it holds.
        unknown: RegistryError,
        /// The rule a phone nobody registered meets.
        refusal: NotAddressable,
    },
    /// An identifier no platform claims and nothing registered.
    #[error("{0}")]
    NotAddressable(NotAddressable),
    /// A UDID nothing registered, while simctl could not be asked whether
    /// it is a simulator: refused, since what it is is not known, but not
    /// as a phone nobody registered.
    #[error(
        "{device} is not registered here, and whether it is a simulator could not be read: \
         simctl did not answer ({why}). A simulator needs no registration, but smix does not \
         address a device it cannot name as one; run the command again once simctl answers"
    )]
    SimctlUnanswered {
        /// The UDID as given.
        device: String,
        /// What stopped simctl.
        why: String,
    },
    /// An emulator alias, while adb gave no list to find its AVD in.
    #[error(
        "{alias} names an emulator, and whether and where it is running could not be read: \
         {why}. Run the command again once `adb devices` answers"
    )]
    AdbUnanswered {
        /// The alias as given.
        alias: String,
        /// What became of the list.
        why: String,
    },
    /// An emulator alias whose AVD is not running, whose emulator is here
    /// and not answering adb, or whose identity was never recorded.
    #[error("{alias} names an emulator that cannot be reached now: {address:?}")]
    Emulator {
        /// The alias as given.
        alias: String,
        /// Its registry entry.
        sim: Box<RegisteredSim>,
        /// What adb said about it.
        address: EmulatorAddress,
    },
}

impl From<NotAddressable> for TargetError {
    fn from(e: NotAddressable) -> Self {
        Self::NotAddressable(e)
    }
}

fn class_of(sim: &RegisteredSim) -> Known {
    Known::Registered(DeviceClass {
        physical: sim.kind.is_physical(),
    })
}

impl<S: Sources> Host<S> {
    /// [`Self::emulator_address`], with a list that was not read said as
    /// the failure of `alias`.
    ///
    /// # Errors
    ///
    /// [`TargetError::AdbUnanswered`].
    pub fn alias_address(
        &self,
        alias: &str,
        sim: &RegisteredSim,
    ) -> Result<EmulatorAddress, TargetError> {
        self.emulator_address(sim)
            .map_err(|e| TargetError::AdbUnanswered {
                alias: alias.to_string(),
                why: e.to_string(),
            })
    }

    /// What simctl says of a UDID nothing registered.
    fn known_to_simctl(&self, udid: &str) -> Result<Known, TargetError> {
        match self.simulators() {
            Ok(listed) if listed.iter().any(|r| r.udid.eq_ignore_ascii_case(udid)) => {
                Ok(Known::UnregisteredVirtual)
            }
            Ok(_) => Ok(Known::Unknown),
            Err(e) => Err(TargetError::SimctlUnanswered {
                device: udid.to_string(),
                why: e.to_string(),
            }),
        }
    }

    /// Whether the platform itself calls the identifier `id` a simulator or
    /// an emulator, whatever a registry book says of it: simctl lists it, or
    /// adb's own name for an emulator is its form.
    ///
    /// # Errors
    ///
    /// [`TargetError::NotAddressable`] when neither does, and
    /// [`TargetError::SimctlUnanswered`] when simctl could not be asked.
    pub fn platform_calls_it_virtual(&self, id: &str) -> Result<(), TargetError> {
        let known = if registry::is_emulator_serial(id) {
            Known::UnregisteredVirtual
        } else if registry::is_udid(id) {
            self.known_to_simctl(id)?
        } else {
            Known::Unknown
        };
        Ok(smix_lease::may_address(id, known)?)
    }

    /// Which device `name` is, and whether it may be addressed at all.
    ///
    /// A UDID is addressable when it is registered or simctl lists it; an
    /// `emulator-<port>` serial always is (a platform names it virtual);
    /// anything else must be in the registry. An emulator alias becomes
    /// the serial its AVD runs as now, since a serial is a port and the
    /// AVD may have taken another one.
    ///
    /// A phone given back here is asked about again before anything more is
    /// sent to it; see [`crate::Phone::guarded`].
    ///
    /// # Errors
    ///
    /// [`TargetError`] naming what stopped it.
    pub fn address(&self, name: &str) -> Result<Addressed, TargetError> {
        let addressed = self.addressed(name)?;
        if addressed.kind.is_physical() {
            let _phone = crate::Phone::of(&addressed.id).guarded();
        }
        Ok(addressed)
    }

    fn addressed(&self, name: &str) -> Result<Addressed, TargetError> {
        if registry::is_udid(name) {
            let udid = name.to_ascii_uppercase();
            let sim = self.registered(&udid);
            let known = match sim {
                Some(s) => class_of(s),
                None => self.known_to_simctl(&udid)?,
            };
            smix_lease::may_address(&udid, known)?;
            return Ok(Addressed {
                id: udid,
                alias: None,
                kind: sim.map_or(DeviceKind::Simulator, |s| s.kind),
                moved_from: None,
            });
        }
        if registry::is_emulator_serial(name) {
            smix_lease::may_address(name, Known::UnregisteredVirtual)?;
            return Ok(Addressed {
                id: name.to_string(),
                alias: None,
                kind: DeviceKind::Emulator,
                moved_from: None,
            });
        }
        let resolved = match self.registry().resolve_ref(name) {
            Ok(r) => r,
            Err(unknown @ RegistryError::UnknownDevice { .. }) => {
                return Err(TargetError::Unknown {
                    device: name.to_string(),
                    unknown,
                    refusal: NotAddressable {
                        device: name.to_string(),
                    },
                });
            }
            Err(e) => return Err(e.into()),
        };
        let sim = self
            .registered(name)
            .expect("a name the registry resolved is one it holds");
        smix_lease::may_address(name, class_of(sim))?;
        let alias = Some(resolved.alias);
        if sim.kind != DeviceKind::Emulator {
            return Ok(Addressed {
                id: resolved.id,
                alias,
                kind: sim.kind,
                moved_from: None,
            });
        }
        match self.alias_address(name, sim)? {
            EmulatorAddress::At { serial } => Ok(Addressed {
                id: serial,
                alias,
                kind: DeviceKind::Emulator,
                moved_from: None,
            }),
            EmulatorAddress::MovedTo { serial, recorded } => Ok(Addressed {
                id: serial,
                alias,
                kind: DeviceKind::Emulator,
                moved_from: Some(recorded),
            }),
            address => Err(TargetError::Emulator {
                alias: name.to_string(),
                sim: Box::new(sim.clone()),
                address,
            }),
        }
    }
}

//! Which platform drives a device, and which port its runner is on.

use smix_lease::Resource;
use smix_runner_wire::{DEFAULT_ANDROID_RUNNER_PORT, DEFAULT_IOS_RUNNER_PORT};
use smix_simctl::registry::DeviceKind;

use crate::TargetError;
use crate::host::{Host, Sources};

/// The platform whose runner drives a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// An iOS simulator or iPhone, through the XCUITest runner.
    Ios,
    /// An Android emulator or phone, through the instrumentation runner.
    Android,
}

impl Platform {
    /// The platform a kind of device is driven through.
    #[must_use]
    pub fn of(kind: DeviceKind) -> Self {
        match kind {
            DeviceKind::Emulator | DeviceKind::PhysicalAndroid => Self::Android,
            DeviceKind::Simulator | DeviceKind::PhysicalIos => Self::Ios,
        }
    }

    /// The port a runner of this platform listens on when nothing names
    /// another.
    #[must_use]
    pub fn default_port(self) -> u16 {
        match self {
            Self::Ios => DEFAULT_IOS_RUNNER_PORT,
            Self::Android => DEFAULT_ANDROID_RUNNER_PORT,
        }
    }
}

/// Which rung of the ladder a port came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortFrom {
    /// The command's own `--runner-port`.
    Flag,
    /// `SMIX_RUNNER_PORT`.
    Env,
    /// The runner smix brought up on the device, still running.
    Ledger,
    /// The device's registered `runnerPort`.
    Registry,
    /// The platform's default.
    Default,
}

/// What a command was told about the runner it should reach.
#[derive(Debug, Clone, Default)]
pub struct Ask<'a> {
    /// The device, as named, if one was.
    pub device: Option<&'a str>,
    /// `--runner-port`.
    pub port: Option<u16>,
    /// `SMIX_RUNNER_PORT`, already read.
    pub env_port: Option<u16>,
    /// `--platform`.
    pub platform: Option<Platform>,
}

impl Ask<'_> {
    /// Read the environment only when a flag did not already select a port.
    pub fn with_process_env(mut self) -> Result<Self, crate::BadEnvPort> {
        if self.port.is_none() {
            self.env_port = crate::env_port_here()?;
        }
        Ok(self)
    }
}

/// The runner a command should reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The port to dial.
    pub port: u16,
    /// Where the port came from.
    pub port_from: PortFrom,
    /// The platform to drive.
    pub platform: Platform,
}

/// No platform could be told for the runner a command would reach.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoPlatform {
    /// A device nothing classifies.
    #[error(
        "cannot tell which platform {0} is — it is not in the registry, and neither \
         adb nor simctl lists it. Pass --platform to say it once, or register it \
         (`smix sim register <alias> --device <id> --kind emulator|simulator`) so the \
         platform is read from the device."
    )]
    Device(String),
    /// An emulator serial nobody registered, while adb gave no list.
    #[error(
        "cannot tell which platform {device} is — it is not in the registry, and whether adb \
         lists it could not be read: {why}. Run the command again once adb answers, or pass \
         --platform android to say it once."
    )]
    AdbUnanswered {
        /// The serial as named.
        device: String,
        /// What became of the list.
        why: String,
    },
    /// A UDID nobody registered, while simctl gave no list.
    #[error(
        "cannot tell which platform {device} is — it is not in the registry, and whether simctl \
         lists it could not be read: {why}. Run the command again once `xcrun simctl list \
         devices` answers, or pass --platform ios to say it once."
    )]
    SimctlUnanswered {
        /// The UDID as named.
        device: String,
        /// What became of the list.
        why: String,
    },
    /// No device, and the port's registered devices disagree.
    #[error(
        "runner port {0} has devices of more than one platform registered on it \
         (both an iOS and an Android device name it), so which one a verb without \
         --device should drive is a coin toss. Pass --device to say which."
    )]
    MixedPort(u16),
}

impl<S: Sources> Host<S> {
    /// The port the runner smix brought up on `device` answers on, while
    /// the process the ledger recorded for it is still the one running.
    ///
    /// It comes ahead of the registry's `runnerPort`: that is where a
    /// runner for the device is meant to be bound, this is where one is.
    /// `Ok(None)` when the machine has no ledger directory, the device no
    /// ledger, or the ledger no live runner.
    ///
    /// # Errors
    ///
    /// [`TargetError::PortUnreadable`] when the ledger, or whether its
    /// runner still runs, could not be read, and
    /// [`TargetError::AdbUnanswered`] when an emulator alias's serial could
    /// not: falling through to the registry or the default would dial a
    /// runner nobody chose.
    pub fn recorded_runner_port(&self, device: &str) -> Result<Option<u16>, TargetError> {
        let Some(leases) = self.leases() else {
            return Ok(None);
        };
        let id = match self.registered(device) {
            Some(sim) if sim.kind == DeviceKind::Emulator && sim.udid != device => {
                use smix_simctl::registry::EmulatorAddress;
                match self.alias_address(device, sim)? {
                    EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } => {
                        serial
                    }
                    EmulatorAddress::NotRunning { .. }
                    | EmulatorAddress::NotAnswering { .. }
                    | EmulatorAddress::NoIdentityRecorded { .. } => return Ok(None),
                }
            }
            Some(sim) => sim.udid.clone(),
            None => device.to_string(),
        };
        let unreadable = |source| TargetError::PortUnreadable {
            device: device.to_string(),
            ledger: smix_lease::store::lease_path(leases, &id)
                .map_or_else(|_| id.clone(), |p| p.display().to_string()),
            source,
        };
        let Some(lease) = smix_lease::store::read(leases, &id)
            .map_err(|e| unreadable(crate::PortReadError::Lease(e)))?
        else {
            return Ok(None);
        };
        for r in lease.known_resources() {
            if let Resource::Runner { port, proc, .. }
            | Resource::AndroidRunner { port, proc, .. } = r
            {
                let probe = self.probe(proc).map_err(|e| {
                    unreadable(crate::PortReadError::Process {
                        pid: proc.pid,
                        port: *port,
                        source: e,
                    })
                })?;
                if probe.identity_matches {
                    return Ok(Some(*port));
                }
            }
        }
        Ok(None)
    }

    /// Which platform `ask` is about: said outright, the device's own
    /// kind, or — with no device — the kind of every registered device
    /// whose runner is on the port being dialled, when they agree.
    ///
    /// # Errors
    ///
    /// [`NoPlatform`] when nothing tells.
    pub fn platform(&self, ask: &Ask<'_>, port: u16) -> Result<Platform, NoPlatform> {
        if let Some(p) = ask.platform {
            return Ok(p);
        }
        if let Some(device) = ask.device {
            return self
                .kind_of(device)?
                .map(Platform::of)
                .ok_or_else(|| NoPlatform::Device(device.to_string()));
        }
        let mut holders = self
            .registry()
            .registry
            .all()
            .filter(|(_, sim)| sim.runner_port == Some(port))
            .map(|(_, sim)| Platform::of(sim.kind));
        match holders.next() {
            None => Ok(Platform::Ios),
            Some(first) if holders.all(|p| p == first) => Ok(first),
            Some(_) => Err(NoPlatform::MixedPort(port)),
        }
    }

    /// The port `ask` should dial, and where it came from: `--runner-port`, then
    /// `SMIX_RUNNER_PORT`, then the device's live runner, then its
    /// registered `runnerPort`, then its platform's default.
    ///
    /// # Errors
    ///
    /// [`TargetError::PortUnreadable`] when the device's ledger cannot be
    /// read, [`TargetError::NoPlatform`] when the default depends on a
    /// platform nothing tells.
    pub fn port(&self, ask: &Ask<'_>) -> Result<(u16, PortFrom), TargetError> {
        if let Some(p) = ask.port {
            return Ok((p, PortFrom::Flag));
        }
        if let Some(p) = ask.env_port {
            return Ok((p, PortFrom::Env));
        }
        let Some(device) = ask.device else {
            let platform = ask.platform.unwrap_or(Platform::Ios);
            return Ok((platform.default_port(), PortFrom::Default));
        };
        if let Some(p) = self.recorded_runner_port(device)? {
            return Ok((p, PortFrom::Ledger));
        }
        if let Some(p) = self.registered(device).and_then(|s| s.runner_port) {
            return Ok((p, PortFrom::Registry));
        }
        let platform = match ask.platform {
            Some(said) => said,
            None => self
                .kind_of(device)?
                .map(Platform::of)
                .ok_or_else(|| NoPlatform::Device(device.to_string()))?,
        };
        Ok((platform.default_port(), PortFrom::Default))
    }

    /// The runner `ask` should reach: the port by [`Self::port`], the
    /// platform by [`Self::platform`].
    ///
    /// # Errors
    ///
    /// As [`Self::port`], and [`TargetError::NoPlatform`] when the
    /// platform cannot be told.
    pub fn target(&self, ask: &Ask<'_>) -> Result<Target, TargetError> {
        let (port, port_from) = self.port(ask)?;
        let platform = self.platform(ask, port)?;
        Ok(Target {
            port,
            port_from,
            platform,
        })
    }
}

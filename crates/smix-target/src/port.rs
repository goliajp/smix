//! Which platform drives a device, and which port its runner is on.

use smix_lease::Resource;
use smix_runner_wire::{DEFAULT_ANDROID_RUNNER_PORT, DEFAULT_IOS_RUNNER_PORT};
use smix_simctl::registry::DeviceKind;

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
    /// The command's own `--port`.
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
    /// `--port`.
    pub port: Option<u16>,
    /// `SMIX_RUNNER_PORT`, already read.
    pub env_port: Option<u16>,
    /// `--platform`.
    pub platform: Option<Platform>,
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
         (`smix sim register <alias> --udid <id> --kind emulator|simulator`) so the \
         platform is read from the device."
    )]
    Device(String),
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
    pub fn recorded_runner_port(&self, device: &str) -> Option<u16> {
        let id = self
            .registered(device)
            .map_or_else(|| device.to_string(), |s| s.udid.clone());
        let lease = smix_lease::store::read(self.leases()?, &id).ok()??;
        lease.known_resources().find_map(|r| match r {
            Resource::Runner { port, proc, .. } | Resource::AndroidRunner { port, proc, .. } => {
                smix_lease::store::probe(proc)
                    .identity_matches
                    .then_some(*port)
            }
            _ => None,
        })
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
                .kind_of(device)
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

    /// The runner `ask` should reach: the port by `--port`, then
    /// `SMIX_RUNNER_PORT`, then the device's live runner, then its
    /// registered `runnerPort`, then its platform's default; and the
    /// platform by [`Self::platform`].
    ///
    /// # Errors
    ///
    /// [`NoPlatform`] when the platform cannot be told.
    pub fn target(&self, ask: &Ask<'_>) -> Result<Target, NoPlatform> {
        let named = ask
            .port
            .map(|p| (p, PortFrom::Flag))
            .or_else(|| ask.env_port.map(|p| (p, PortFrom::Env)));
        let (port, port_from) = match (named, ask.device) {
            (Some(n), _) => n,
            (None, None) => (DEFAULT_IOS_RUNNER_PORT, PortFrom::Default),
            (None, Some(device)) => self
                .recorded_runner_port(device)
                .map(|p| (p, PortFrom::Ledger))
                .or_else(|| {
                    self.registered(device)
                        .and_then(|s| s.runner_port)
                        .map(|p| (p, PortFrom::Registry))
                })
                .unwrap_or_else(|| {
                    let platform = ask
                        .platform
                        .or_else(|| self.kind_of(device).map(Platform::of))
                        .unwrap_or_else(|| {
                            if device.starts_with("emulator-") {
                                Platform::Android
                            } else {
                                Platform::Ios
                            }
                        });
                    (platform.default_port(), PortFrom::Default)
                }),
        };
        let platform = self.platform(ask, port)?;
        Ok(Target {
            port,
            port_from,
            platform,
        })
    }
}

//! Which device a command means, and how to reach its runner.
//!
//! A [`Host`] is one command's look at the machine: the registry it opens
//! with, and the ledgers, simctl's device list and adb's, each read the
//! first time an answer needs it and never again. On it,
//! [`Host::address`] says which device a name is and whether it may be
//! addressed, [`Host::target`] which port and platform reach its runner,
//! and [`Host::names`] every name the device goes by.

mod address;
mod env_port;
pub mod environment;
mod host;
mod port;
pub mod port_owner;
pub mod registration;
mod unanswering;

pub use address::{Addressed, PortReadError, TargetError};
pub use env_port::{BadEnvPort, RUNNER_PORT_ENV, env_port, env_port_here};
pub use host::{Host, ScopeNames, Sources, SystemSources};
pub use port::{Ask, NoPlatform, Platform, PortFrom, Target};
pub use registration::{Phone, Unregistered};
pub use smix_adb::{AdbError, EmulatorProcess, ListedDevice};

#[cfg(test)]
mod tests;

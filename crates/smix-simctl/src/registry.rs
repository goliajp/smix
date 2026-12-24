//! The device registry — deterministic device addressing.
//!
//! Records live in the `smix-store` under `.smix/`. A pre-store
//! `sims.json` sitting beside it is imported on open and then left
//! alone; smix never writes that file again.
//!
//! Every smix device operation targets either an explicit UDID or an
//! alias recorded in this file. Resolution never consults the live
//! simulator set: the registry file is the only mapping source, so a
//! given input always resolves to the same device regardless of what
//! happens to be booted on the machine.

mod address;
mod books;
mod consent;
mod fold;
mod import;
mod load_or_say;
mod merged;
mod migrate;
mod opt_in;
mod read;
#[cfg(test)]
mod read_only_tests;
mod refusal;
mod runner_bundle_prefix;
mod write;
pub use address::*;
pub use consent::{Allowed, Consent, RecordedOptIn, RowOptIn};
use import::{open_store, read_store, said_allowed_beside};
use merged::Withheld;
pub use merged::{Divergence, MergedRegistry, Resolved, Source};
pub use migrate::{BookRow, MigrationReport};
pub use opt_in::RevokedConsent;
pub use refusal::Refusal;
pub use runner_bundle_prefix::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Failure variants for registry load / device-ref resolution.
#[derive(Debug, Error)]
pub enum RegistryError {
    /// Registry file could not be read.
    #[error("cannot read sim registry {path}: {source}")]
    Io {
        /// Path that failed to read.
        path: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Registry file is not valid registry JSON.
    #[error("malformed sim registry {path}: {detail}")]
    Malformed {
        /// Path that failed to parse.
        path: String,
        /// Parser-side detail.
        detail: String,
    },
    /// Input is neither a UDID nor a recorded alias.
    #[error(
        "unknown device ref {device_ref:?} — pass an explicit UDID or one of \
         the recorded aliases: {}",
        known.join(", ")
    )]
    UnknownDevice {
        /// The input that failed to resolve.
        device_ref: String,
        /// Alias keys and device names available in the registry.
        known: Vec<String>,
    },
    /// This machine's registry and a checkout's legacy book give one alias
    /// to two different devices.
    #[error("{}", diverged_message(alias, machine, checkouts))]
    Diverged {
        /// The alias both books claim.
        alias: String,
        /// The machine registry's path and the identifier it holds.
        machine: (PathBuf, String),
        /// Each checkout book that disagrees, and the identifier it holds.
        checkouts: Vec<(PathBuf, String)>,
    },
    /// A revoke stopped part way: a write failed.
    #[error(
        "the opt-in to destructive actions is still recorded on {}: the registry could not be \
         written ({source}). Run it again:\n  smix sim revoke-destructive --device {}",
        aliases.join(", "), aliases.first().map_or("<device>", |a| a)
    )]
    StillAllowed {
        /// The aliases of the device the opt-in was not taken back from.
        aliases: Vec<String>,
        /// The write that failed.
        source: Box<RegistryError>,
    },
}

fn diverged_message(
    alias: &str,
    machine: &(PathBuf, String),
    checkouts: &[(PathBuf, String)],
) -> String {
    let others = checkouts
        .iter()
        .map(|(p, id)| format!("{} says {id}", p.display()))
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "`{alias}` names two devices: this machine's registry ({}) says {}, and {others}. \
         A checkout's book is read, never written, and it does not get to decide which \
         device an alias drives — so nothing was driven. Make them agree: correct that \
         file (smix does not edit it), or record the device on this machine with \
         `smix sim register --device <id> {alias}`.",
        machine.0.display(),
        machine.1
    )
}

/// The shape of a pre-store `.smix/sims.json`.
#[derive(Deserialize)]
struct LegacyBook {
    #[serde(default)]
    sims: BTreeMap<String, RegisteredSim>,
}

/// What kind of device a registry entry names.
///
/// The distinction exists for one reason: what smix is allowed to do to
/// it. A simulator can be erased and rebuilt in a minute; a phone in
/// somebody's pocket cannot. §9#1 hangs the destructive-action guard off
/// this field.
///
/// Defaults to `Simulator` when the field is absent, and that direction
/// is deliberate. Every registry written before this field existed was
/// written by a simulator; reading those as physical would lock a working
/// setup behind an opt-in nobody asked for. Guessing "simulator" costs at
/// most one missing gate on a device that never needed it — guessing
/// "physical" breaks people who did nothing wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    /// iOS Simulator.
    #[default]
    Simulator,
    /// Android emulator.
    Emulator,
    /// A physical iPhone or iPad.
    PhysicalIos,
    /// A physical Android device.
    PhysicalAndroid,
}

impl DeviceKind {
    /// Every kind, so nothing has to keep its own copy of the list.
    ///
    /// It lived as a local `const ALL` inside a CLI helper, which meant a
    /// fifth kind would have compiled everywhere and been silently
    /// missing from that one table. The list belongs beside the enum it
    /// lists (`code/derive-dont-copy`).
    pub const ALL: [DeviceKind; 4] = [
        DeviceKind::Simulator,
        DeviceKind::Emulator,
        DeviceKind::PhysicalIos,
        DeviceKind::PhysicalAndroid,
    ];

    /// The kind as smix spells it, in `--json` and on the command line.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            DeviceKind::Simulator => "simulator",
            DeviceKind::Emulator => "emulator",
            DeviceKind::PhysicalIos => "physical-ios",
            DeviceKind::PhysicalAndroid => "physical-android",
        }
    }

    /// Is this a device somebody might be carrying around?
    #[must_use]
    pub fn is_physical(self) -> bool {
        match self {
            DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => true,
            DeviceKind::Simulator | DeviceKind::Emulator => false,
        }
    }
}

/// One registered simulator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredSim {
    /// Human-chosen device name (also usable as an alias).
    #[serde(rename = "deviceName")]
    pub device_name: String,
    /// What kind of device this is. Absent in registries written before
    /// physical devices were addressable — see [`DeviceKind`] for why
    /// that reads as `Simulator`.
    #[serde(default)]
    pub kind: DeviceKind,
    /// What this row records of the opt-in to destructive actions:
    /// recorded once, until it is taken back, and not per command. The
    /// device's answer is [`MergedRegistry::consent`]'s, over every row.
    #[serde(default, rename = "destructiveOptIn")]
    pub destructive_opt_in: RowOptIn,
    /// CoreSimulator UDID.
    pub udid: String,
    /// Runtime identifier.
    pub runtime: String,
    /// Device type identifier.
    ///
    /// Apple's `SimDeviceType` for a simulator. For an emulator this is
    /// where the AVD name used to live, and rows written before
    /// [`Self::avd_name`] existed still keep it there — read it through
    /// that method rather than from here, which is named after the
    /// other half of its rows.
    #[serde(rename = "deviceType")]
    pub device_type: String,
    /// Which AVD an emulator row names.
    ///
    /// The serial is a slot: `emulator-5554` belongs to whoever booted
    /// first, so a row holding only a serial names a stranger the moment
    /// somebody else takes that port. The AVD name survives a reboot and
    /// a slot change, and it is the name `smix sim boot` already starts
    /// the device by.
    #[serde(default, rename = "avdName", skip_serializing_if = "Option::is_none")]
    pub avd_name: Option<String>,
    /// Desired BCP 47 locale tag (e.g. `"en-US"`, `"ja-JP"`). When set,
    /// `smix sim boot` enforces it via
    /// `defaults write -g AppleLanguages + AppleLocale` and reboots the
    /// sim if the current locale differs. `None` (field absent) =
    /// honor whatever locale the sim boots with, no enforcement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Desired runner port (SmixRunner FlyingFox HTTP port). When set,
    /// `smix runner up --device <alias>` binds the runner to this port instead
    /// of the CLI default 22087. Two sims can then run their own runner
    /// in parallel without port collision
    /// (e.g. `sim-a.runnerPort = 22087` + `sim-b.runnerPort = 22088`).
    /// Falls through to `--runner-port` flag or `SMIX_RUNNER_PORT` env
    /// when absent.
    #[serde(
        default,
        rename = "runnerPort",
        skip_serializing_if = "Option::is_none"
    )]
    pub runner_port: Option<u16>,
}

impl RegisteredSim {
    /// Whether `id` names this row's platform identifier.
    #[must_use]
    pub fn matches_id(&self, id: &str) -> bool {
        same_identifier(self.kind, &self.udid, id)
    }

    /// The AVD this row names, when it names one.
    ///
    /// Reads the field, then the place the value lived before that field
    /// existed. One reader, so the two spellings cannot drift apart —
    /// and only for emulators: `deviceType` on a simulator row carries
    /// Apple's device type, and reading that as an identity would invent
    /// an AVD named `com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro`.
    pub fn avd_name(&self) -> Option<&str> {
        if self.kind != DeviceKind::Emulator {
            return None;
        }
        self.avd_name
            .as_deref()
            .or(Some(self.device_type.as_str()))
            .filter(|a| !a.is_empty())
    }
}

/// What [`SimRegistry::register`] did with the alias.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterOutcome {
    /// The alias did not exist; a new row was written.
    Added,
    /// The alias existed; its row was replaced.
    Updated,
}

/// Loaded view of the registry, keyed by alias.
#[derive(Debug, Default, Clone)]
pub struct SimRegistry {
    sims: BTreeMap<String, RegisteredSim>,
}

/// Put an identifier in the form its platform matches on.
///
/// Normalise what has a normal form; preserve what is matched verbatim.
///
/// Apple's identifiers are hex and canonically upper-case, and this is
/// not a style preference: `devicectl` was measured on 2026-08-06 to
/// reject the lower-case spelling of a UDID it accepts in upper-case
/// (`ERROR: The specified device was not found`). Upper-casing therefore
/// rescues a typed-in identifier rather than mangling it.
///
/// `adb` matches serials byte for byte, so there is nothing to rescue and
/// everything to break: `EMULATOR-5554` is not a device, and neither is a
/// vendor serial that came with lower-case letters in it.
///
/// Done once, here, where the kind is known — never again downstream. A
/// value normalised twice by two different rules is how `sim resolve` came
/// to hand out `EMULATOR-5554`.
#[must_use]
pub fn canonical_identifier(kind: DeviceKind, id: &str) -> String {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => id.to_ascii_uppercase(),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => id.to_string(),
    }
}

fn same_identifier(kind: DeviceKind, first: &str, second: &str) -> bool {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => first.eq_ignore_ascii_case(second),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => first == second,
    }
}

/// Whether `s` is an adb emulator serial.
///
/// `adb` is the one naming these, so this recognises rather than guesses:
/// an emulator is `emulator-<port>`, and a physical device answers with a
/// hardware serial that never takes that form. Case matters — `adb`
/// matches serials verbatim and `EMULATOR-5554` is not a device.
#[must_use]
pub fn is_emulator_serial(s: &str) -> bool {
    s.strip_prefix("emulator-")
        .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
}

/// Resolve a caller-supplied path to the `.smix` directory holding the
/// store.
///
/// Callers pass either form: `SMIX_SIMS_JSON` documents a file, while
/// discovery yields a directory. Accepting both is also what lets the
/// pre-store test suite keep exercising the legacy import path
/// unchanged, instead of being rewritten into agreement with the code
/// it is supposed to check.
pub fn store_dir(path: &Path) -> PathBuf {
    smix_dir(path)
}

fn smix_dir(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e == "json") {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    }
}

/// A store failure at `path`, as the registry reports it.
fn io_at<E: std::fmt::Display>(path: &Path) -> impl Fn(E) -> RegistryError + '_ {
    move |e| RegistryError::Io {
        path: path.display().to_string(),
        source: std::io::Error::other(e.to_string()),
    }
}

#[cfg(test)]
mod kind_tests;

#[cfg(test)]
mod avd_name_tests;
#[cfg(test)]
mod emulator_address_tests;

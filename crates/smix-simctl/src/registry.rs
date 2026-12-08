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
mod load_or_say;
mod migrate;
mod read;
#[cfg(test)]
mod read_only_tests;
mod write;
pub use address::*;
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

/// One alias, two devices: this machine's answer and each checkout book
/// that disagrees with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    /// The machine registry's path and the identifier it holds.
    pub machine: (PathBuf, String),
    /// Each checkout book that disagrees, and the identifier it holds.
    pub checkouts: Vec<(PathBuf, String)>,
}

/// Which book an answer came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// This machine's registry — where device facts live (§9 #9).
    Machine(PathBuf),
    /// A checkout's book that the machine registry does not also hold.
    Checkout(PathBuf),
    /// The one registry `SMIX_SIMS_JSON` names.
    Named(PathBuf),
    /// No book: the reference was the identifier itself.
    Literal,
}

/// A device reference answered, with the book the answer came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The identifier the platform addresses the device by.
    pub id: String,
    /// The alias the reference matched (the reference itself for a raw id).
    pub alias: String,
    /// Which book answered.
    pub source: Source,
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
    /// Whether destructive actions have been allowed on this device.
    ///
    /// Only consulted for physical devices; a simulator is never gated.
    /// Recorded once here rather than confirmed per command, because a
    /// confirmation that must be typed every time ends up in a script,
    /// which is the same as not having one.
    #[serde(default, rename = "destructiveOptIn")]
    pub destructive_opt_in: bool,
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

/// What a migration did, per alias.
///
/// Reported rather than summarised as a count. A migration is a one-way
/// door and the thing somebody needs afterwards is the ability to look
/// up one device by name and see what happened to it.
#[derive(Debug, Default, Clone)]
pub struct MigrationReport {
    /// Aliases the destination did not have.
    pub added: Vec<String>,
    /// Aliases that were already there, pointing at the same device.
    pub unchanged: Vec<String>,
    /// Aliases that were already there and whose record changed —
    /// which, under [`SimRegistry::merge`], can only mean consent
    /// narrowed.
    pub narrowed: Vec<String>,
    /// Sources that opened and held nothing.
    pub empty: Vec<PathBuf>,
    /// Sources that would not open, and why.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// Every registry this machine can read, folded into one.
#[derive(Debug, Default, Clone)]
pub struct MergedRegistry {
    /// The merged view, with this machine's registry as the authority.
    ///
    /// This used to say that which book a device came from was not
    /// visible here, deliberately, because a device is a device. Two
    /// things came of that on 2026-09-24: a checkout's legacy book that
    /// gave an alias to another device won whenever its UDID sorted
    /// first, and a consumer lost an hour to a harness reading a book
    /// smix no longer answered from, with nothing saying which book
    /// smix did answer from. [`Self::sources`] and [`Self::diverged`]
    /// are the answer to both.
    pub registry: SimRegistry,
    /// Aliases a checkout is the only holder of, and which checkout.
    ///
    /// Not an error — those devices work. It is the one thing a caller
    /// has to be able to say out loud, because a record only one tree
    /// holds is a record the next tree cannot act on, and the whole
    /// point of moving these was that "check who owns this runner" can
    /// be carried out from anywhere.
    pub unmigrated: BTreeMap<String, PathBuf>,
    /// Which book each alias in [`Self::registry`] came from.
    pub sources: BTreeMap<String, Source>,
    /// Aliases the machine and a checkout give to different devices.
    pub diverged: BTreeMap<String, Divergence>,
}

impl MergedRegistry {
    /// Resolve a device reference, naming the book that answered.
    ///
    /// An alias the machine and a checkout give to different devices is
    /// refused rather than answered: the checkout's book may stop a
    /// decision and be named as evidence, and nothing more (§9 #9).
    pub fn resolve_ref(&self, device_ref: &str) -> Result<Resolved, RegistryError> {
        let alias = self.matched_alias(device_ref);
        if let Some(a) = alias.as_deref().or(Some(device_ref))
            && let Some(d) = self.diverged.get(a)
        {
            return Err(RegistryError::Diverged {
                alias: a.to_string(),
                machine: d.machine.clone(),
                checkouts: d.checkouts.clone(),
            });
        }
        let id = self.registry.resolve(device_ref)?;
        let (alias, source) = match alias {
            Some(a) => {
                let src = self.sources.get(&a).cloned().unwrap_or(Source::Literal);
                (a, src)
            }
            None => (device_ref.to_string(), Source::Literal),
        };
        Ok(Resolved { id, alias, source })
    }

    /// The alias a reference names: the key itself, or the entry whose
    /// device name or identifier it is.
    fn matched_alias(&self, device_ref: &str) -> Option<String> {
        let sims = self.registry.sims();
        if sims.contains_key(device_ref) {
            return Some(device_ref.to_string());
        }
        sims.iter()
            .find(|(_, s)| s.device_name == device_ref || s.udid.eq_ignore_ascii_case(device_ref))
            .map(|(a, _)| a.clone())
    }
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

/// The store under `path` for a read: `None`, and nothing created, when
/// there is neither a store nor a legacy file to fold in.
fn read_store(path: &Path) -> Result<Option<smix_store::Store>, RegistryError> {
    let dir = smix_dir(path);
    if dir.join("sims.json").is_file() {
        return open_store(path).map(Some);
    }
    smix_store::Store::open_existing(&dir).map_err(io_at(&dir))
}

/// Open the store under `path` and fold in any legacy `sims.json`
/// sitting beside it.
///
/// The legacy file is read, never written and never removed: a user who
/// has to go back to a pre-store smix must still find their registry.
fn open_store(path: &Path) -> Result<smix_store::Store, RegistryError> {
    let dir = smix_dir(path);
    std::fs::create_dir_all(&dir).map_err(|source| RegistryError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    let store = smix_store::Store::open(&dir).map_err(io_at(&dir))?;
    let legacy = dir.join("sims.json");
    smix_store::import_legacy_records(&store.sims(), &legacy, "sims").map_err(|e| {
        RegistryError::Malformed {
            path: legacy.display().to_string(),
            detail: e.to_string(),
        }
    })?;
    Ok(store)
}

#[cfg(test)]
mod kind_tests;

#[cfg(test)]
mod avd_name_tests;
#[cfg(test)]
mod emulator_address_tests;

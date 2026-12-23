//! Where the ledger lives, and how the world is probed to fill in
//! [`Facts`].
//!
//! Everything here does I/O; nothing here judges. The split is what lets
//! `assess` be tested without a filesystem, and it is why this module is
//! deliberately dull.

use crate::{Facts, Held, HolderProbe, Lease, ProcIdentity, Resource, Row};
use std::path::{Path, PathBuf};

mod compare;
mod holder_check;
mod mutate;
mod release;
pub use compare::*;
use holder_check::*;
pub use mutate::*;
pub use release::drop_process_rows_except;

/// Why a ledger operation failed.
#[derive(Debug, thiserror::Error)]
pub enum LeaseError {
    /// Filesystem failure.
    #[error("lease I/O failed at {path}: {source}")]
    Io {
        /// Path involved.
        path: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// The ledger is not readable as a lease.
    #[error(
        "lease ledger {path} is malformed: {detail}\n\
         Every smix on this machine reads this record, and it says what is \
         still open on this device, so smix will not guess at it and will not \
         remove it. Whether to set it aside is for the person at this machine \
         to decide: if you are acting for them, ask them first. \
         `smix lease clear {}` sets it aside and keeps the file under another \
         name.",
        device_of(path)
    )]
    Malformed {
        /// Path involved.
        path: String,
        /// Parser detail.
        detail: String,
    },
    /// A record kept beside the ledgers, or a checkout's old ledger, does not
    /// parse: `smix lease clear` reaches neither.
    #[error(
        "the record {path} is malformed: {detail}\n\
         smix will not guess at it and will not remove it. Whether to move it \
         out of the way is for the person at this machine to decide: if you \
         are acting for them, ask them first."
    )]
    MalformedRecord {
        /// Path involved.
        path: String,
        /// Parser detail.
        detail: String,
    },
    /// A device id that cannot be a filename.
    #[error(
        "device id {device_id:?} is not addressable — expected a UDID or \
         serial (letters, digits, '.', '_', '-')"
    )]
    BadDeviceId {
        /// The rejected input.
        device_id: String,
    },
    /// A process the ledger names could not be looked up, so whether it
    /// is alive is unknown.
    #[error("cannot tell whether pid {pid} is alive: {why}")]
    Unverifiable {
        /// The pid the ledger names.
        pid: u32,
        /// Why the process table could not answer.
        why: String,
    },
}

/// The `--device` a ledger's path is about.
fn device_of(path: &str) -> String {
    match Path::new(path)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
    {
        Some(id) => crate::holder::device_flag(id),
        None => "--device <device>".into(),
    }
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> LeaseError + '_ {
    move |source| LeaseError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// Where this machine keeps smix's data.
///
/// The one resolver. Seven functions across four crates each worked
/// this out for themselves, and three of them reached through
/// `dirs::home_dir()`, which does not consult `XDG_DATA_HOME` at all —
/// so with that variable set the runner tree and the press-timing table
/// landed in different places. It lives in this crate because this
/// crate is below everything that needs it: the registry, the capsule
/// and the adapter all depend on leases, and none of them is depended
/// on by it.
///
/// `SMIX_MACHINE_DIR` first, so a test can point the whole machine
/// somewhere disposable without touching a real one.
///
/// `None` when the machine has no home for it — neither variable set.
/// Callers say so rather than guessing, because the fallback that used
/// to be guessed at was the working directory.
#[must_use]
pub fn machine_root() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SMIX_MACHINE_DIR") {
        return Some(PathBuf::from(p));
    }
    if let Some(d) = std::env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(d).join("smix"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/smix"))
}

/// The directory holding one ledger file per device.
///
/// A type rather than a `&Path`: when the ledgers moved from checkouts to
/// the machine, twenty-five call sites taking a workspace root still
/// compiled and still wrote device facts into trees. Its sibling `owners`
/// holds whose each device's resources are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseDir(PathBuf);

impl LeaseDir {
    /// This machine's ledger directory.
    ///
    /// `None` when the machine has no home for it — see
    /// [`machine_root`]. Callers say so rather than falling back to
    /// somewhere, because the somewhere that used to be fallen back to
    /// was the working directory.
    #[must_use]
    pub fn machine() -> Option<Self> {
        machine_root().map(|r| Self(r.join("leases")))
    }

    /// A directory named outright.
    ///
    /// Two callers need this and no others should: a test pointing at a
    /// tempdir, and `lease migrate` reading a book somebody wrote before
    /// these moved.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Every device this directory holds a ledger for; none when the
    /// directory does not exist yet.
    ///
    /// One ledger is one `<device>.json`, and this is the one definition
    /// of it, so `vanished.jsonl` beside them is never read as a device.
    ///
    /// # Errors
    ///
    /// [`LeaseError::Io`] when the directory or one of its entries cannot
    /// be read, or an entry's name is not UTF-8: a device left out of the
    /// list is a device every caller would read as free.
    pub fn device_ids(&self) -> Result<Vec<String>, LeaseError> {
        ledger_ids_in(&self.0)
    }
}

fn ledger_ids_in(dir: &Path) -> Result<Vec<String>, LeaseError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err(dir)(e)),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let name = entry.map_err(io_err(dir))?.file_name();
        let Some(name) = name.to_str() else {
            return Err(io_err(dir)(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("an entry's name is not UTF-8: {}", name.to_string_lossy()),
            )));
        };
        if let Some(id) = name.strip_suffix(".json") {
            ids.push(id.to_string());
        }
    }
    ids.sort();
    Ok(ids)
}

impl std::fmt::Display for LeaseDir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.display().fmt(f)
    }
}

/// Path of one device's ledger.
///
/// The device id becomes a filename, so it is checked rather than
/// trusted. A UDID and an Android serial are both alphanumeric with
/// separators; anything else — a path separator above all — is refused
/// instead of sanitised, because a silently rewritten id would address a
/// different device than the caller named.
pub fn lease_path(dir: &LeaseDir, device_id: &str) -> Result<PathBuf, LeaseError> {
    check_device_id(device_id)?;
    Ok(dir.path().join(format!("{device_id}.json")))
}

/// The one definition of a device id that may become a filename; the
/// held-settings records are named the same way.
pub(crate) fn check_device_id(device_id: &str) -> Result<(), LeaseError> {
    let ok = !device_id.is_empty()
        && device_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(LeaseError::BadDeviceId {
            device_id: device_id.to_string(),
        })
    }
}

/// Read a device's ledger. `Ok(None)` means no lease; a ledger that
/// exists but cannot be parsed is an error, never an absence.
///
/// Reporting a corrupt ledger as "no lease" would hand the device to the
/// next caller along with an orphaned runner and a half-written video the
/// ledger was the only record of.
pub fn read(dir: &LeaseDir, device_id: &str) -> Result<Option<Lease>, LeaseError> {
    let path = lease_path(dir, device_id)?;
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(&path)(e)),
    };
    let lease: Lease = serde_json::from_slice(&bytes).map_err(|e| LeaseError::Malformed {
        path: path.display().to_string(),
        detail: e.to_string(),
    })?;
    scrub(dir, &path, &bytes, &lease);
    Ok(Some(lease))
}

/// Rewrite a ledger an older smix wrote with a secret in a command line,
/// once, as this one writes it. Only when the file is still the one read:
/// a ledger someone wrote meanwhile was written by a smix that leaves the
/// secret out, or is theirs to finish. A failure leaves the file as it
/// was; reading it does not depend on this.
fn scrub(dir: &LeaseDir, path: &Path, bytes: &[u8], lease: &Lease) {
    let Ok(disk) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return;
    };
    if !holds_a_secret(&disk) {
        return;
    }
    if std::fs::read(path).is_ok_and(|now| now == bytes) {
        let _ = write(dir, lease);
    }
}

/// Whether any `cmd` anywhere in a ledger still carries what
/// [`redacted`] leaves out.
fn holds_a_secret(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => m.iter().any(|(k, v)| match v {
            serde_json::Value::String(c) if k == "cmd" => redacted(c) != *c,
            v => holds_a_secret(v),
        }),
        serde_json::Value::Array(a) => a.iter().any(holds_a_secret),
        _ => false,
    }
}

fn redact_value(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, v) in m.iter_mut() {
                match v {
                    serde_json::Value::String(c) if k == "cmd" => *c = redacted(c),
                    v => redact_value(v),
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(redact_value),
        _ => {}
    }
}

pub(crate) fn serialize_redacted<S: serde::Serializer>(cmd: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&redacted(cmd))
}

/// Write a ledger, atomically.
///
/// Temp file plus rename, the same discipline the store uses: a process
/// killed mid-write is exactly the case this whole module exists for, and
/// it must not be the case that leaves a truncated ledger behind.
pub fn write(dir: &LeaseDir, lease: &Lease) -> Result<(), LeaseError> {
    let path = lease_path(dir, &lease.device_id)?;
    std::fs::create_dir_all(dir.path()).map_err(io_err(dir.path()))?;
    let malformed = |e: serde_json::Error| LeaseError::Malformed {
        path: path.display().to_string(),
        detail: e.to_string(),
    };
    let next = serde_json::to_value(lease).map_err(malformed)?;
    let kept = unknown_fields_on_disk(&path)
        .map(|(disk, seen)| crate::carry::carry_forward(&disk, &seen, next.clone()))
        .filter(|kept| *kept != next);
    let json = match kept {
        Some(kept) => serde_json::to_vec_pretty(&kept),
        None => serde_json::to_vec_pretty(lease),
    }
    .map_err(malformed)?;
    let tmp = dir
        .path()
        .join(format!(".{}.{}.tmp", lease.device_id, std::process::id()));
    std::fs::write(&tmp, &json).map_err(io_err(&tmp))?;
    std::fs::rename(&tmp, &path).map_err(io_err(&path))?;
    crate::owners::keep_only(dir, lease)
}

/// The ledger on disk and the same ledger after a round trip through this
/// binary's types — or `None` when there is none, it cannot be read, or the
/// round trip loses nothing, which is every write but one made after a
/// newer smix wrote the file.
fn unknown_fields_on_disk(path: &Path) -> Option<(serde_json::Value, serde_json::Value)> {
    let mut disk: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    // a secret an older smix wrote is not a field to carry forward
    redact_value(&mut disk);
    let lease: Lease = serde_json::from_value(disk.clone()).ok()?;
    let seen = serde_json::to_value(&lease).ok()?;
    (seen != disk).then_some((disk, seen))
}

/// Drop a device's ledger. Absent is success — release is idempotent.
pub fn remove(dir: &LeaseDir, device_id: &str) -> Result<(), LeaseError> {
    let path = lease_path(dir, device_id)?;
    crate::owners::forget(dir, device_id)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err(&path)(e)),
    }
}

/// Take a ledger that does not parse out of the way, keeping the file: the
/// next command finds nothing recorded, and a person can still read what was
/// there. The path it has now.
pub fn set_aside(dir: &LeaseDir, device_id: &str) -> Result<PathBuf, LeaseError> {
    let path = lease_path(dir, device_id)?;
    let at = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let kept = dir.path().join(format!("{device_id}.json.malformed-{at}"));
    if kept.exists() {
        return Err(io_err(&kept)(std::io::ErrorKind::AlreadyExists.into()));
    }
    std::fs::rename(&path, &kept).map_err(io_err(&path))?;
    crate::owners::forget(dir, device_id)?;
    Ok(kept)
}

pub use crate::holder::{PsFacts, identify_self, is_running, redacted};
mod proc_row;
pub use proc_row::proc_row;

/// Now, RFC3339.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[cfg(test)]
mod redaction_tests;

#[cfg(test)]
mod tests;

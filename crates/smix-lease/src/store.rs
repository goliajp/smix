//! Where the ledger lives, and how the world is probed to fill in
//! [`Facts`].
//!
//! Everything here does I/O; nothing here judges. The split is what lets
//! `assess` be tested without a filesystem, and it is why this module is
//! deliberately dull.

use crate::{Facts, Held, HolderProbe, Lease, ProcIdentity, Resource, Row};
use std::path::{Path, PathBuf};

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
         It records what is still open on this device, so smix will not \
         guess at it. Inspect the file, then delete it to start clean."
    )]
    Malformed {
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

    /// Every device this directory holds a ledger for.
    ///
    /// One ledger is one `<device>.json`, and this is the one definition
    /// of it, so `vanished.jsonl` beside them is never read as a device.
    #[must_use]
    pub fn device_ids(&self) -> Vec<String> {
        ledger_ids_in(&self.0)
    }
}

fn ledger_ids_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".json")
                .map(str::to_string)
        })
        .collect();
    ids.sort();
    ids
}

/// Two books saying different things about one device.
///
/// Not an error and not a verdict — a reason to stop. The machine
/// ledger stays the only input to a decision; what a tree holds was
/// written by whatever smix that tree last ran, and on this machine
/// that was still 3.0.0 an hour and a half after the ledgers moved.
/// Merging the two would let that binary go on giving orders; ignoring
/// it is what left a live runner looking abandoned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerDivergence {
    /// The tree has a ledger for a device the machine does not.
    ///
    /// The completeness answer: this is what `lease migrate` would
    /// bring over.
    OnlyInCheckout {
        /// The device.
        device_id: String,
    },
    /// Both have one and they do not match.
    Disagrees {
        /// The device.
        device_id: String,
        /// What differs, in enough detail to go and look. Both pids
        /// rather than "they differ": somebody has to be able to run
        /// `ps` on each and find out which session is real.
        detail: String,
    },
}

impl LedgerDivergence {
    /// The device this is about.
    #[must_use]
    pub fn device_id(&self) -> &str {
        match self {
            Self::OnlyInCheckout { device_id } | Self::Disagrees { device_id, .. } => device_id,
        }
    }
}

/// What, if anything, the two books disagree about.
///
/// Pure: fed what each side holds, it never looks at a disk or a
/// process. The judging is separated from the reading for the reason
/// the rest of this crate is — a rule reachable only by having the
/// right two files on a real machine is a rule nobody checks.
///
/// A device only the machine has is not a divergence. Every device
/// registered since the move is that, and reporting it would put a line
/// on every report for ever.
#[must_use]
pub fn compare(
    device_id: &str,
    machine: Option<&Lease>,
    checkout: Option<&Lease>,
) -> Option<LedgerDivergence> {
    match (machine, checkout) {
        (_, None) => None,
        (None, Some(_)) => Some(LedgerDivergence::OnlyInCheckout {
            device_id: device_id.to_string(),
        }),
        (Some(m), Some(c)) => {
            if m == c {
                return None;
            }
            let mut parts: Vec<String> = Vec::new();
            if m.holder != c.holder {
                parts.push(format!(
                    "holder: machine says pid {}, the tree says pid {}",
                    m.holder.pid, c.holder.pid
                ));
            }
            let procs = |l: &Lease| -> Vec<String> {
                l.resources
                    .iter()
                    .map(|row| match row {
                        // Listed, not skipped: two ledgers differing
                        // only in a row neither side can read would
                        // otherwise print as identical.
                        Row::Unnamed(_) => {
                            format!("unnamed {}", row.unnamed_kind().unwrap_or_default())
                        }
                        Row::Known(Resource::Runner { port, proc, .. }) => {
                            format!("runner :{port} pid {}", proc.pid)
                        }
                        Row::Known(Resource::AndroidRunner { port, proc, .. }) => {
                            format!("android runner :{port} pid {}", proc.pid)
                        }
                        Row::Known(Resource::PortForward {
                            local_port, proc, ..
                        }) => format!("forward :{local_port} pid {}", proc.pid),
                        Row::Known(Resource::ReversePort {
                            device_port,
                            host_port,
                            ..
                        }) => format!("reverse :{device_port} -> :{host_port}"),
                        Row::Known(Resource::Supervisor { proc }) => {
                            format!("supervisor pid {}", proc.pid)
                        }
                        Row::Known(Resource::Recording { proc, .. }) => {
                            format!("recording pid {}", proc.pid)
                        }
                        Row::Known(Resource::Booted { by_us }) => format!("booted by_us={by_us}"),
                        Row::Known(Resource::Claimed { at, reason }) => match reason {
                            Some(why) => format!("claimed at {at}: {why}"),
                            None => format!("claimed at {at}"),
                        },
                        Row::Known(Resource::Emulator { avd, .. }) => format!("emulator {avd}"),
                        Row::Known(Resource::Environment { changes }) => {
                            format!("environment ({} changed)", changes.len())
                        }
                    })
                    .collect()
            };
            let (mp, cp) = (procs(m), procs(c));
            if mp != cp {
                parts.push(format!(
                    "open: machine has [{}], the tree has [{}]",
                    mp.join(", "),
                    cp.join(", ")
                ));
            }
            if parts.is_empty() {
                parts.push(format!(
                    "the records differ but not in the holder or in what is open \
                     — machine heartbeat {}, tree heartbeat {}",
                    m.heartbeat_at, c.heartbeat_at
                ));
            }
            Some(LedgerDivergence::Disagrees {
                device_id: device_id.to_string(),
                detail: parts.join("; "),
            })
        }
    }
}

/// Every device the two books disagree about, over the union of both.
///
/// Over the union rather than over the machine's list, because a device
/// only the tree knows about is the thing a person most needs told: it
/// is invisible from every other checkout.
#[must_use]
pub fn survey(machine: &LeaseDir, checkout: &CheckoutLedgers) -> Vec<LedgerDivergence> {
    let mut ids: Vec<String> = checkout.device_ids();
    ids.extend(machine.device_ids());
    ids.sort();
    ids.dedup();
    ids.iter()
        .filter_map(|id| {
            let m = read(machine, id).ok().flatten();
            let c = checkout.read(id).ok().flatten();
            compare(id, m.as_ref(), c.as_ref())
        })
        .collect()
}

/// A tree's old ledger book.
///
/// Read, and nothing else. There is no way to hand one of these to the
/// writing half of this module, and that is the whole point of it being
/// a separate type: what a checkout holds was written by whatever smix
/// that tree last ran, which on this machine on 2026-08-11 was 3.0.0 —
/// still writing into `.smix/leases` ninety-one minutes after the
/// ledgers moved. Its contents are evidence about a divergence. They
/// are not an input to a decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutLedgers(PathBuf);

impl CheckoutLedgers {
    /// The book under `path`, which may or may not exist.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    /// The `.smix/leases` at or above `start`, if a tree there has one.
    #[must_use]
    pub fn discover(start: &Path) -> Option<Self> {
        let mut dir = Some(start);
        while let Some(d) = dir {
            let candidate = d.join(".smix").join("leases");
            if candidate.is_dir() {
                return Some(Self(candidate));
            }
            dir = d.parent();
        }
        None
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Every device this book has a ledger for.
    ///
    /// An unreadable directory is an empty one here: a book nobody can
    /// open cannot disagree with anything, and refusing to answer would
    /// stop the commands that merely wanted to know whether it did.
    #[must_use]
    pub fn device_ids(&self) -> Vec<String> {
        ledger_ids_in(&self.0)
    }

    /// One device's ledger, as this tree has it.
    ///
    /// # Errors
    ///
    /// Malformed JSON, or an id that cannot be a filename. A ledger that
    /// exists and will not parse is an error rather than an absence, for
    /// the same reason [`read`] gives: reported as "no ledger" it would
    /// read as agreement.
    pub fn read(&self, device_id: &str) -> Result<Option<Lease>, LeaseError> {
        read(&LeaseDir(self.0.clone()), device_id)
    }

    /// Where this book keeps one device's ledger, whether or not it is
    /// there.
    ///
    /// # Errors
    ///
    /// An id that cannot be a filename, as [`lease_path`].
    pub fn ledger_path(&self, device_id: &str) -> Result<PathBuf, LeaseError> {
        lease_path(&LeaseDir(self.0.clone()), device_id)
    }
}

impl std::fmt::Display for CheckoutLedgers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.display().fmt(f)
    }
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

/// What `ps` said about a pid.
///
/// Separated from the judgement so the judgement can be tested. The
/// judgement used to be "`ps` answered, so it is alive", and a
/// `<defunct>` process answers.
#[derive(Debug, Clone)]
pub struct PsFacts {
    /// `lstart=` — the start time, which is what makes a pid an identity.
    pub started_at: String,
    /// `command=`.
    pub cmd: String,
    /// `state=` — `S`, `R`, `Z`, sometimes with flags after it.
    pub state: String,
}

/// Is there still a process there?
///
/// A zombie is not. It has exited; what is left is a row in the process
/// table waiting for its parent to collect the exit status, and it
/// answers `ps -o lstart=` with the time the process it used to be
/// started. On 2026-08-11 that was enough to make a ledger report a live
/// runner on a device that had had none since 8 August: the recorded
/// start time and the zombie's matched to the character.
///
/// Anything unrecognised reads as running. Reading an unfamiliar state
/// as dead would let the next command settle a live session; the cost of
/// the other direction is a wait.
#[must_use]
pub fn is_running(facts: &PsFacts) -> bool {
    !facts.state.starts_with('Z')
}

/// Look up a live process by pid.
///
/// `None` for a pid with no process behind it — including a zombie,
/// which has one only in the sense that the table still lists it.
pub fn identify(pid: u32) -> Option<ProcIdentity> {
    let facts = crate::procinfo::facts(pid)?;
    if !is_running(&facts) {
        return None;
    }
    Some(ProcIdentity {
        pid,
        started_at: facts.started_at,
        cmd: redacted(&facts.cmd),
    })
}

/// A command line as a ledger keeps and shows it: the values of `--env`
/// (an app's environment, often an account and its password) and of
/// `--unlock-pin` left out. Ledgers are files any session on the machine
/// reads, and `smix status` prints them.
#[must_use]
pub fn redacted(cmd: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut next_is = None::<&str>;
    for w in cmd.split(' ') {
        match next_is.take() {
            Some("--env") => {
                out.push(
                    w.split_once('=')
                        .map_or_else(|| "…".into(), |(k, _)| format!("{k}=…")),
                );
                continue;
            }
            Some(_) => {
                out.push("…".into());
                continue;
            }
            None => {}
        }
        if w == "--env" || w == "--unlock-pin" {
            next_is = Some(if w == "--env" {
                "--env"
            } else {
                "--unlock-pin"
            });
            out.push(w.into());
        } else if let Some(v) = w.strip_prefix("--env=") {
            out.push(
                v.split_once('=')
                    .map_or_else(|| "--env=…".into(), |(k, _)| format!("--env={k}=…")),
            );
        } else if w.starts_with("--unlock-pin=") {
            out.push("--unlock-pin=…".into());
        } else {
            out.push(w.into());
        }
    }
    out.join(" ")
}

/// This process, as the ledger will record it.
///
/// The start time comes from `ps` rather than from a clock read at
/// startup, so that what is written is the same string a later probe will
/// read back. Two different ways of spelling the same instant would never
/// compare equal, and the comparison is the entire point.
pub fn identify_self() -> ProcIdentity {
    let pid = std::process::id();
    identify(pid).unwrap_or_else(|| ProcIdentity {
        pid,
        // `ps` failing on our own pid is not a state we can be in while
        // running, but the type says it can be. An empty start time
        // compares equal to nothing, so a ledger written this way is
        // reclaimable rather than permanently held — the safe direction.
        started_at: String::new(),
        cmd: redacted(&std::env::args().collect::<Vec<_>>().join(" ")),
    })
}

/// Is the recorded process still the one at that pid?
pub fn probe(recorded: &ProcIdentity) -> HolderProbe {
    match identify(recorded.pid) {
        None => HolderProbe {
            pid_exists: false,
            identity_matches: false,
        },
        Some(live) => HolderProbe {
            pid_exists: true,
            identity_matches: !recorded.started_at.is_empty()
                && live.started_at == recorded.started_at,
        },
    }
}

/// Now, RFC3339.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Record a resource against a device, creating the ledger if this is
/// the first thing opened on it.
///
/// A resource of the same kind replaces the one already recorded rather
/// than stacking beside it. A device has one runner, one recording, and
/// one boot state; a second row for any of them would be a second thing
/// to tear down that never existed.
pub fn add_resource(dir: &LeaseDir, device_id: &str, resource: Resource) -> Result<(), LeaseError> {
    let now = now_rfc3339();
    let mut lease = read(dir, device_id)?.unwrap_or_else(|| Lease {
        device_id: device_id.to_string(),
        holder: identify_self(),
        acquired_at: now.clone(),
        heartbeat_at: now.clone(),
        resources: Vec::new(),
    });
    // Starting something under a holder that holds nothing makes this
    // process the holder: the other is not this resource's owner.
    if crate::is_process_backed(&resource) && !crate::holds_something(&lease) {
        lease.holder = identify_self();
    }
    let same_kind = std::mem::discriminant(&resource);
    // A row this binary cannot read is never what is being replaced, so
    // it survives the de-duplication. Every `retain` in this file
    // defaults the unnamed row to kept for the same reason: dropping
    // what you could not read is the one outcome worse than refusing to
    // read it.
    lease.resources.retain(|row| {
        row.known()
            .is_none_or(|r| std::mem::discriminant(r) != same_kind)
    });
    let owned = crate::owners::current().filter(|_| crate::owners::takes_an_owner(&resource));
    let kind = crate::owners::kind_of(&resource);
    lease.resources.push(Row::Known(resource));
    lease.heartbeat_at = now.clone();
    write(dir, &lease)?;
    match owned {
        Some(owner) => crate::owners::note(dir, device_id, &kind, &owner, &now),
        None => Ok(()),
    }
}

/// Write down that this device was booted, without losing an earlier
/// answer to the same question.
///
/// `by_us` is about one transition, off to on, so `true` is sticky: a later
/// call finding the device already up learns nothing about it, and only a
/// shutdown (which drops the row) ends it. A boot this call performed over
/// a ledger nobody holds starts a new lease, because that ledger is the
/// device's previous life; writing into it handed the new life a dead
/// holder and an old `acquired_at`, and its departure was then never kept
/// (2026-09-25). A ledger a live process holds is written into as before.
pub fn record_boot(dir: &LeaseDir, device_id: &str, by_us: bool) -> Result<(), LeaseError> {
    // A live holder — this process among them — keeps its ledger.
    if by_us && let Some(previous) = read(dir, device_id)? {
        let held = probe(&previous.holder);
        if !(held.pid_exists && held.identity_matches) {
            remove(dir, device_id)?;
        }
    }
    let already = read(dir, device_id)?.is_some_and(|l| {
        l.known_resources()
            .any(|r| matches!(r, Resource::Booted { by_us: true }))
    });
    add_resource(
        dir,
        device_id,
        Resource::Booted {
            by_us: by_us || already,
        },
    )
}

/// Record a route the device dials, keyed by the port it dials.
///
/// [`add_resource`] replaces a row of the same kind, which is right for
/// the one-per-device resources it was written for and wrong here: a
/// device can dial several host services at once, and a second route
/// must not evict the first. Re-opening the same device port restates
/// it, because that is what adb does with it.
pub fn record_reverse(
    dir: &LeaseDir,
    device_id: &str,
    serial: &str,
    device_port: u16,
    host_port: u16,
) -> Result<(), LeaseError> {
    let now = now_rfc3339();
    let mut lease = read(dir, device_id)?.unwrap_or_else(|| Lease {
        device_id: device_id.to_string(),
        holder: identify_self(),
        acquired_at: now.clone(),
        heartbeat_at: now.clone(),
        resources: Vec::new(),
    });
    lease.resources.retain(|row| !names_route(row, device_port));
    lease.resources.push(Row::Known(Resource::ReversePort {
        device_port,
        host_port,
        serial: serial.to_string(),
    }));
    lease.heartbeat_at = now;
    write(dir, &lease)
}

/// Forget one route, named by the port the device dials.
///
/// Same ending as [`drop_resource_kind`]: a ledger left holding nothing
/// worth tearing down is removed rather than kept as a husk that reads
/// like an occupied device.
pub fn drop_reverse(dir: &LeaseDir, device_id: &str, device_port: u16) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease.resources.retain(|row| !names_route(row, device_port));
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }
}

/// Is this row the route the device dials on `device_port`?
///
/// A row nobody can read is never it — the same default every `retain`
/// in this file takes, for the same reason: dropping what you could not
/// read is worse than refusing to read it.
fn names_route(row: &Row, device_port: u16) -> bool {
    matches!(
        row.known(),
        Some(Resource::ReversePort { device_port: p, .. }) if *p == device_port
    )
}

/// Write down that this holder answers for a device it did not boot, and
/// why. The row `record_boot` cannot write (`by_us: true` would hand a
/// teardown somebody else's device). Claiming twice restates, not adds.
pub fn record_claim(dir: &LeaseDir, device_id: &str, reason: &str) -> Result<(), LeaseError> {
    add_resource(
        dir,
        device_id,
        Resource::Claimed {
            at: now_rfc3339(),
            reason: Some(reason.to_string()),
        },
    )
}

/// Whether a ledger still says anything a later command must reason about.
///
/// Two kinds of row say nothing on their own: a boot row for a device
/// this holder found already up (it is not ours to shut down, so there
/// is nothing to tear down), and the row naming which AVD an emulator
/// is (it describes the device; it holds nothing). A ledger left with
/// only those is a husk that reads like an occupied device — and, for the
/// identity row, one that would later be read as a device that vanished,
/// when all that happened is that smix shut it down itself.
fn worth_keeping(lease: &Lease) -> bool {
    lease.resources.iter().any(|row| {
        row.known().is_none_or(|r| match r {
            // Rows that say something about a device without holding
            // anything that must be cleaned up. A new kind of row has to
            // be put on one side of this line by whoever adds it.
            Resource::Booted { by_us: false } | Resource::Emulator { .. } => false,
            Resource::Booted { by_us: true }
            // what it records is still to be put back
            | Resource::Environment { .. }
            | Resource::Runner { .. }
            | Resource::Recording { .. }
            | Resource::Supervisor { .. }
            | Resource::AndroidRunner { .. }
            | Resource::PortForward { .. }
            | Resource::ReversePort { .. }
            | Resource::Claimed { .. } => true,
        })
    })
}

/// Forget every resource of one kind, and the ledger itself once nothing
/// worth tearing down is left.
pub fn drop_resource_kind(
    dir: &LeaseDir,
    device_id: &str,
    sample: &Resource,
) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    let kind = std::mem::discriminant(sample);
    lease.resources.retain(|row| {
        row.known()
            .is_none_or(|r| std::mem::discriminant(r) != kind)
    });
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }
}

/// Forget every process-backed row, keeping the device's boot state.
///
/// What a lease covers is the things a holder started; whether smix
/// turned the device on is a separate fact with a longer life. Dropping
/// the boot row here would lose the right to shut down a device smix
/// booted, which is the one thing that stops teardown from turning off
/// somebody else's device — and from leaving its own running.
pub fn drop_process_rows(dir: &LeaseDir, device_id: &str) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease
        .resources
        .retain(|row| row.known().is_none_or(|r| !crate::is_process_backed(r)));
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }
}

/// Drop the process rows this holder opened, keeping the ones it
/// inherited.
///
/// [`drop_process_rows`] predates adoption, when a freshly acquired
/// lease was always empty and every process row was therefore the
/// holder's own. An adopter's lease starts with the previous session's
/// services in it — a runner, its forwarder — and dropping those rows on
/// release erased the ledger's memory of processes that were still
/// running. The forwarder that nothing could find again was exactly
/// this: alive, serving, and written down nowhere.
pub fn drop_process_rows_except(
    dir: &LeaseDir,
    device_id: &str,
    keep: &[Resource],
) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease.resources.retain(|row| {
        row.known()
            .is_none_or(|r| !crate::is_process_backed(r) || keep.contains(r))
    });
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }
}

/// Point the ledger's holder at a different process.
///
/// `smix record start` needs this: the recording outlives the command
/// that started it, so leaving that command as the holder would have the
/// very next smix command find a dead holder with a live recording — read
/// it as an orphan, and stop the recording somebody deliberately started.
/// Handing the holder role to the recording process itself makes the
/// ledger say what is true: this device is busy for as long as that
/// process runs.
pub fn set_holder(dir: &LeaseDir, device_id: &str, holder: ProcIdentity) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease.holder = holder;
    lease.heartbeat_at = now_rfc3339();
    write(dir, &lease)
}

/// Gather everything `assess` needs.
pub fn collect_facts(dir: &LeaseDir, device_id: &str) -> Result<Facts, LeaseError> {
    let existing = read(dir, device_id)?.map(|lease| {
        let holder = probe(&lease.holder);
        // Only a runner speaks for "somebody is using this device".
        //
        // A recording is a session's *output*, not the session. Counting
        // it as occupancy sounds harmless and quietly breaks the thing
        // this whole mechanism is for: a session killed mid-recording
        // leaves a `simctl` child still writing, and if that child makes
        // the device read as in-use, nothing will ever send it the SIGINT
        // that writes the mp4 trailer. The file stays unplayable and the
        // ledger row stays forever, waiting for a holder that is dead.
        //
        // A recording nobody is left to stop is exactly an orphan, and
        // orphans are what reconcile is for.
        let any_resource_alive = lease.resources.iter().any(|row| match row {
            // "I cannot read this row" is not "this row is dead". Answering
            // dead would let a reconcile reclaim a device on the strength
            // of something it could not examine — the shape of an empty
            // predicate, and here it would take a newer smix's session
            // with it.
            Row::Unnamed(_) => true,
            Row::Known(r) => match r {
            // A runner — either platform's — is the session itself.
            Resource::Runner { proc, .. } | Resource::AndroidRunner { proc, .. } => {
                let p = probe(proc);
                p.pid_exists && p.identity_matches
            }
            // A supervisor is not a session either: it is the thing that
            // restarts one. A live supervisor with no live runner is a
            // sidecar watching nothing, and treating it as occupancy
            // would keep the device claimed by a session that has ended.
            // A forwarder is a pipe, not a session — same reasoning as
            // a recording. A pipe nobody is talking through does not make
            // a device busy, and counting it as occupancy would leave an
            // abandoned one running forever.
            Resource::Supervisor { .. }
            | Resource::Recording { .. }
            | Resource::PortForward { .. }
            // Neither is a claim: it is a statement about who answers for
            // a device, and nothing about it can be probed for liveness.
            | Resource::Booted { .. }
            | Resource::Claimed { .. }
            // A name, not a process.
            | Resource::Emulator { .. }
            | Resource::Environment { .. }
            // A route is a row in the adb server. There is no process
            // to probe, so it can never make a device look busy — the
            // same answer `PortForward` gets, for a nearer reason.
            | Resource::ReversePort { .. } => false,
            },
        });
        Held {
            lease,
            holder,
            any_resource_alive,
        }
    });
    Ok(Facts {
        existing,
        now: now_rfc3339(),
        self_pid: std::process::id(),
    })
}

#[cfg(test)]
mod redaction_tests {
    use super::redacted;

    #[test]
    fn a_ledger_keeps_no_secret_a_command_line_carried() {
        assert_eq!(
            redacted("smix run --env QA_EMAIL=a@b.jp --env QA_PASSWORD=hunter2 flow.yaml"),
            "smix run --env QA_EMAIL=… --env QA_PASSWORD=… flow.yaml"
        );
        assert_eq!(
            redacted("smix sim boot qip --unlock-pin 1234 --wait 600"),
            "smix sim boot qip --unlock-pin … --wait 600"
        );
        assert_eq!(redacted("smix run --env=K=v x"), "smix run --env=K=… x");
        assert_eq!(
            redacted("smix tap --device x text:Env"),
            "smix tap --device x text:Env"
        );
    }

    #[test]
    fn a_ledger_an_older_smix_wrote_is_rewritten_without_the_secret() {
        let root = std::env::temp_dir().join(format!("smix-scrub-{}", std::process::id()));
        let dir = super::LeaseDir::at(&root);
        std::fs::create_dir_all(&root).unwrap();
        let old = r#"{"deviceId":"emulator-5590","holder":{"pid":1,"startedAt":"x",
            "cmd":"smix run --env QA_PASSWORD=hunter2 f.yaml"},"acquiredAt":"a","heartbeatAt":"a",
            "resources":[{"kind":"androidRunner","serial":"emulator-5590","port":1,
            "proc":{"pid":2,"startedAt":"y","cmd":"smix run --env QA_PASSWORD=hunter2 f.yaml"}}]}"#;
        let path = super::lease_path(&dir, "emulator-5590").unwrap();
        std::fs::write(&path, old).unwrap();
        let lease = super::read(&dir, "emulator-5590").unwrap().unwrap();
        let on_disk = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        // what the caller reads is the holder as recorded
        assert_eq!(lease.holder.pid, 1);
        assert_eq!(lease.resources.len(), 1);
        assert!(!on_disk.contains("hunter2"), "{on_disk}");
        assert_eq!(on_disk.matches("QA_PASSWORD=…").count(), 2, "{on_disk}");
    }
}

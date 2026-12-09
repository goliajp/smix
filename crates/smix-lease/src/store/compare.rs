use super::*;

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
                        Row::Known(Resource::RunnerBuild {
                            team,
                            bundle_prefix,
                        }) => match bundle_prefix {
                            Some(prefix) => format!("runner built by team {team} as {prefix}"),
                            None => format!("runner built by team {team}"),
                        },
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
///
/// # Errors
///
/// Either book's directory, or one of its ledgers, could not be read.
pub fn survey(
    machine: &LeaseDir,
    checkout: &CheckoutLedgers,
) -> Result<Vec<LedgerDivergence>, LeaseError> {
    let mut ids: Vec<String> = checkout.device_ids()?;
    ids.extend(machine.device_ids()?);
    ids.sort();
    ids.dedup();
    let mut found = Vec::new();
    for id in &ids {
        let m = read(machine, id)?;
        let c = checkout.read(id)?;
        found.extend(compare(id, m.as_ref(), c.as_ref()));
    }
    Ok(found)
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

    /// Every device this book has a ledger for; none when there is no
    /// book.
    ///
    /// # Errors
    ///
    /// As [`LeaseDir::device_ids`].
    pub fn device_ids(&self) -> Result<Vec<String>, LeaseError> {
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

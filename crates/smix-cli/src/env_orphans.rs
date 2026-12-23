//! `cleanup --orphans` for settings: a run that changed a device's
//! environment and died before putting it back left the values from
//! before in the device's ledger. With nobody holding the device any
//! more, they are put back from there — the device itself left as it is.

use crate::cleanup_cmd::guard::{Guard, Stopped};
use crate::running_devices::Runs;
use smix_capsule::emulator_process::{NotOurs, may_be_the_recorded};
use smix_error::Cause;
use smix_lease::procinfo::ProcUnreadable;
use smix_lease::store::LeaseDir;
use smix_lease::{HolderProbe, Resource};

/// A settings row this command read in a device's ledger and kept.
#[derive(Debug, serde::Serialize)]
pub(crate) struct LeftRow {
    device: String,
    /// As `--json` spells a kind; `None` when nothing says which it is.
    kind: Option<&'static str>,
    reason: Kept,
    why: String,
}

/// Why a settings row was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kept {
    /// The process that holds the device still runs.
    HolderRunning,
    /// The device is off.
    NotRunning,
    /// The emulator runs and adb does not list it as ready.
    NotAnswering,
    /// Another emulator is on the port of the one they were changed on.
    AnotherEmulator,
    /// A physical device: a cleanup reaches no phone.
    Physical,
    /// Nothing says what kind of device it is.
    KindUnknown,
    /// Whether the device runs could not be read.
    RunningUnread,
    /// Whether its holder still runs could not be read.
    HolderUnread,
    /// Putting the settings back was tried and did not work.
    PutBackFailed,
    /// A scope prevents changing the settings.
    ScopeProtected,
    /// A dry run: it would have been put back.
    DryRun,
}

impl Kept {
    /// Whether no cleanup will ever settle the row.
    fn only_a_person_ends_it(self) -> bool {
        match self {
            Kept::Physical | Kept::KindUnknown | Kept::AnotherEmulator => true,
            Kept::HolderRunning
            | Kept::NotRunning
            | Kept::NotAnswering
            | Kept::RunningUnread
            | Kept::HolderUnread
            | Kept::PutBackFailed
            | Kept::ScopeProtected
            | Kept::DryRun => false,
        }
    }

    /// Whether keeping the row for this reason fails the command, and for
    /// whom: nothing inside when no party is named. `judged` is the party
    /// of the error a failed read or put-back carries.
    pub(crate) fn failure(self, judged: Option<Cause>) -> Option<Option<Cause>> {
        match self {
            Kept::HolderRunning
            | Kept::NotRunning
            | Kept::NotAnswering
            | Kept::AnotherEmulator
            | Kept::Physical
            | Kept::KindUnknown
            | Kept::ScopeProtected
            | Kept::DryRun => None,
            // the process table of this machine did not answer for the holder
            Kept::HolderUnread => Some(Some(Cause::Host)),
            // simctl's or adb's list, or a close reconcile reports failed,
            // judged by their errors
            Kept::RunningUnread | Kept::PutBackFailed => Some(judged),
        }
    }
}

/// What putting settings back came to.
#[derive(Debug)]
pub(crate) struct Restored {
    /// Those that could not be put back.
    pub(crate) failed: crate::cleanup_cmd::Failures,
    /// Every row read and kept, with why.
    pub(crate) left: Vec<LeftRow>,
}

/// What to do with the settings left changed on a device.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Restore {
    PutBack,
    /// Off, or its holder still runs and its settings are its own.
    Leave,
    /// Whether its holder still runs could not be read: left, and a failure.
    Unverifiable(String),
}

/// [`Restore`] for a device, from what the process table said of its holder.
pub(crate) fn restore_verdict(held: Result<HolderProbe, ProcUnreadable>, running: bool) -> Restore {
    if !running {
        return Restore::Leave;
    }
    match held {
        Err(e) => Restore::Unverifiable(e.0),
        Ok(p) if p.pid_exists && p.identity_matches => Restore::Leave,
        Ok(_) => Restore::PutBack,
    }
}

/// What each setting was before the run that changed it, for the owner
/// of a device this command does not reach.
fn before(changes: &[smix_lease::environment::EnvChange]) -> String {
    let was: Vec<String> = changes
        .iter()
        .map(|c| match &c.app {
            Some(app) => format!("{} of {app} was {:?}", c.setting, c.before),
            None => format!("{} was {:?}", c.setting, c.before),
        })
        .collect();
    format!(
        "Before the run that changed them: {}; `smix status` lists them until they are put back",
        was.join(", ")
    )
}

/// Put back the settings left changed on running devices nobody holds.
/// Says each one, and each row it kept with why.
pub(crate) async fn restore_left_changed(dry_run: bool) -> Result<Restored, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    let running = crate::running_devices::Running::listed().await;
    let mut failed = crate::cleanup_cmd::Failures::default();
    let mut left = Vec::new();
    for id in crate::ledger_walk::device_ids(&leases)? {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            crate::ledger_walk::Entry::Lease(lease) => lease,
            crate::ledger_walk::Entry::Absent => continue,
            // a ledger file of this machine's
            crate::ledger_walk::Entry::Unreadable(said) => {
                failed.add(Some(Cause::Host));
                eprintln!("could not check {id}'s settings: {said}");
                continue;
            }
        };
        let Some(changes) = lease.known_resources().find_map(|r| match r {
            Resource::Environment { changes } => Some(changes.clone()),
            _ => None,
        }) else {
            continue;
        };
        let kind = running.kind(&id).map(crate::outcome::device_kind_word);
        let Some((reason, why, judged)) =
            put_back(&running, &leases, &lease, &id, changes.clone(), dry_run)
        else {
            continue;
        };
        if let Some(party) = reason.failure(judged) {
            failed.add(party);
            eprintln!("could not put back {id}'s settings: {why}");
        } else {
            let mut said = format!(
                "left {id}'s settings as they are: {why}. {}",
                before(&changes)
            );
            if reason.only_a_person_ends_it() {
                said.push_str(&format!(
                    "; a person clears its row with `smix lease clear {}`",
                    smix_lease::holder::device_flag(&id)
                ));
            }
            // with --json stdout is the object, which lists the row
            if crate::outcome::json() {
                eprintln!("{said}");
            } else {
                println!("{said}");
            }
        }
        left.push(LeftRow {
            device: id,
            kind,
            reason,
            why,
        });
    }
    Ok(Restored { failed, left })
}

/// Put `id`'s settings back, or say why its row is kept.
fn put_back(
    running: &crate::running_devices::Running,
    leases: &LeaseDir,
    lease: &smix_lease::Lease,
    id: &str,
    changes: Vec<smix_lease::environment::EnvChange>,
    dry_run: bool,
) -> Option<(Kept, String, Option<Cause>)> {
    let held = smix_lease::holder::probe_checked(&lease.holder);
    let pid = lease.holder.pid;
    // whether it runs is asked only of a device that would be put back
    let verdict = restore_verdict(held, true);
    if verdict == Restore::Leave {
        return Some((
            Kept::HolderRunning,
            format!("its holder pid {pid} still runs, and the settings are that run's"),
            None,
        ));
    }
    match running.has(id) {
        Ok(Runs::Yes) => match may_be_the_recorded(id, leases) {
            Ok(()) => {}
            Err(NotOurs::Another(why)) => {
                let why = format!("{why}. Which of the two a run changed is not known");
                return Some((Kept::AnotherEmulator, why, None));
            }
            Err(NotOurs::Unread(why)) => {
                return Some((Kept::RunningUnread, why, Some(Cause::Host)));
            }
        },
        Ok(Runs::No) => {
            match running.process(id) {
                Ok(None) => {}
                Ok(Some(process)) => {
                    return Some((
                        Kept::NotAnswering,
                        format!(
                            "{id} runs as process {} and adb does not list it as ready, and a \
                             setting is put back through adb",
                            process.pid
                        ),
                        None,
                    ));
                }
                Err(why) => {
                    return Some((Kept::RunningUnread, why, Some(Cause::Host)));
                }
            }
            return Some((
                Kept::NotRunning,
                format!("{id} is not running, and a setting is put back on a running device"),
                None,
            ));
        }
        // nothing was read, so nothing failed either
        Ok(Runs::NotAsked(Some(_), why)) => return Some((Kept::Physical, why, None)),
        Ok(Runs::NotAsked(None, why)) => return Some((Kept::KindUnknown, why, None)),
        Err(why) => return Some((Kept::RunningUnread, why.to_string(), why.party())),
    }
    match verdict {
        Restore::PutBack | Restore::Leave => {}
        Restore::Unverifiable(why) => {
            return Some((
                Kept::HolderUnread,
                format!(
                    "whether its holder pid {pid} still runs could not be read ({why}); \
                     `ps -o pid,lstart,command -p {pid}` checks it"
                ),
                None,
            ));
        }
    }
    let names: Vec<&str> = changes.iter().map(|c| c.setting.as_str()).collect();
    let what = format!(
        "{id}: {} left changed by a run that has ended",
        names.join(", ")
    );
    let action = smix_lease::CleanupAction::RestoreEnvironment {
        device_id: id.to_string(),
        changes,
    };
    let guard = Guard::new(leases, id, lease);
    let result = if dry_run {
        guard.check(&action).map(|()| None)
    } else {
        guard.close(&action).map(Some)
    };
    let outcome = match result {
        Err(Stopped::Scope(why, None)) => return Some((Kept::ScopeProtected, why, None)),
        Err(Stopped::Scope(why, Some(failed))) => {
            let party = crate::cleanup_cmd::party_of(&failed);
            return Some((Kept::PutBackFailed, format!("{failed}; {why}"), party));
        }
        Err(Stopped::Lease(why)) => return Some((Kept::PutBackFailed, why, Some(Cause::Host))),
        Ok(None) => {
            println!("would put back {what}");
            return Some((
                Kept::DryRun,
                "a dry run puts nothing back; without --dry-run they would be".to_string(),
                None,
            ));
        }
        Ok(outcome) => outcome,
    };
    match outcome.as_ref() {
        Some(smix_capsule::reconcile::Outcome::Closed(line)) => {
            eprintln!("put back {line}");
            None
        }
        other => Some((
            Kept::PutBackFailed,
            format!("{what}: {}", as_before(other)),
            other.map_or(Some(Cause::Smix), close_party),
        )),
    }
}

/// Whose failure a put-back that did not close is.
fn close_party(outcome: &smix_capsule::reconcile::Outcome) -> Option<Cause> {
    use smix_capsule::reconcile::Outcome;
    match outcome {
        Outcome::Failed(why) => crate::cleanup_cmd::party_of(why),
        // no answer of a put-back
        Outcome::Closed(_) | Outcome::AlreadyGone(_) | Outcome::Skipped(_) => Some(Cause::Smix),
        // another emulator took the port in between
        Outcome::Refused(_) => Some(Cause::Host),
    }
}

/// The outcome as it was printed when a failed close held its sentence.
fn as_before(outcome: Option<&smix_capsule::reconcile::Outcome>) -> String {
    match outcome {
        Some(smix_capsule::reconcile::Outcome::Failed(why)) => {
            format!("Some(Failed({:?}))", why.to_string())
        }
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests;

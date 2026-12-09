//! `cleanup --orphans` for settings: a run that changed a device's
//! environment and died before putting it back left the values from
//! before in the device's ledger. With nobody holding the device any
//! more, they are put back from there — the device itself left as it is.

use crate::running_devices::Runs;
use smix_lease::procinfo::ProcUnreadable;
use smix_lease::{HolderProbe, Resource};

/// A settings row left in the ledger of a device this command does not
/// ask: a physical one, or one of no known kind.
#[derive(Debug, serde::Serialize)]
pub(crate) struct LeftRow {
    device: String,
    /// As `--json` spells a kind; `None` when nothing says which it is.
    kind: Option<&'static str>,
    why: String,
}

/// What putting settings back came to.
#[derive(Debug)]
pub(crate) struct Restored {
    /// How many could not be put back.
    pub(crate) failed: usize,
    /// Every row left on a device that was not asked.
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

/// How many running devices nobody holds still have settings a restore
/// would put back: its own question, for asking after it ran. `running`
/// is asked only of a device whose settings would be put back if it ran,
/// and its failure to say is this question's failure.
pub(crate) fn left_changed(
    running: impl Fn(&str) -> Result<bool, String>,
) -> Result<usize, String> {
    use crate::ledger_walk::Entry;
    let leases = smix_capsule::runner::machine_leases()?;
    let mut left = 0;
    for id in crate::ledger_walk::device_ids(&leases)? {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            Entry::Lease(lease) => lease,
            Entry::Absent => continue,
            Entry::Unreadable(said) => return Err(said),
        };
        let changed = lease
            .known_resources()
            .any(|r| matches!(r, Resource::Environment { .. }));
        let held = smix_lease::holder::probe_checked(&lease.holder);
        if changed && restore_verdict(held, true) == Restore::PutBack && running(&id)? {
            left += 1;
        }
    }
    Ok(left)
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
/// Says each one, and each row left on a device it does not ask.
pub(crate) async fn restore_left_changed(dry_run: bool) -> Result<Restored, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    let running = crate::running_devices::Running::listed().await;
    let mut failed = 0;
    let mut left = Vec::new();
    for id in crate::ledger_walk::device_ids(&leases)? {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            crate::ledger_walk::Entry::Lease(lease) => lease,
            crate::ledger_walk::Entry::Absent => continue,
            crate::ledger_walk::Entry::Unreadable(said) => {
                failed += 1;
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
        let held = smix_lease::holder::probe_checked(&lease.holder);
        // whether it runs is asked only of a device that would be put back
        let verdict = restore_verdict(held, true);
        if verdict == Restore::Leave {
            continue;
        }
        match running.has(&id) {
            Ok(Runs::Yes) => {}
            Ok(Runs::No) => continue,
            Ok(Runs::NotAsked(kind, why)) => {
                // said and left: nothing was read, so nothing failed either
                let said = format!(
                    "left {id}'s settings as they are: {why}. {}",
                    before(&changes)
                );
                // with --json stdout is the object, which lists the row
                if crate::outcome::json() {
                    eprintln!("{said}");
                } else {
                    println!("{said}");
                }
                left.push(LeftRow {
                    device: id,
                    kind: kind.map(crate::outcome::device_kind_word),
                    why,
                });
                continue;
            }
            Err(why) => {
                failed += 1;
                eprintln!("could not put back {id}'s settings: {why}");
                continue;
            }
        }
        match verdict {
            Restore::PutBack | Restore::Leave => {}
            Restore::Unverifiable(why) => {
                failed += 1;
                let pid = lease.holder.pid;
                eprintln!(
                    "could not put back {id}'s settings: whether its holder pid {pid} still runs \
                     could not be read ({why}); `ps -o pid,lstart,command -p {pid}` checks it"
                );
                continue;
            }
        }
        let names: Vec<&str> = changes.iter().map(|c| c.setting.as_str()).collect();
        let what = format!(
            "{id}: {} left changed by a run that has ended",
            names.join(", ")
        );
        if dry_run {
            println!("would put back {what}");
            continue;
        }
        let action = smix_lease::CleanupAction::RestoreEnvironment {
            device_id: id.clone(),
            changes,
        };
        match smix_capsule::reconcile::execute(&[action]).first() {
            Some(smix_capsule::reconcile::Outcome::Closed(line)) => eprintln!("put back {line}"),
            other => {
                failed += 1;
                eprintln!("could not put back {what}: {other:?}");
            }
        }
    }
    Ok(Restored { failed, left })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_put_back_only_when_the_holder_is_known_to_be_gone() {
        let probe = |alive| {
            Ok(HolderProbe {
                pid_exists: alive,
                identity_matches: alive,
            })
        };
        match restore_verdict(Err(ProcUnreadable("read /proc/7/stat: EIO".into())), true) {
            Restore::Unverifiable(why) => assert!(why.contains("EIO"), "{why}"),
            other => panic!("a holder that could not be read was judged {other:?}"),
        }
        assert_eq!(restore_verdict(probe(false), true), Restore::PutBack);
        assert_eq!(restore_verdict(probe(true), true), Restore::Leave);
        assert_eq!(
            restore_verdict(probe(false), false),
            Restore::Leave,
            "it is off"
        );
    }
}

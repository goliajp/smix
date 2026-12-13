//! Close only the resources one owner recorded against a device.

use super::{Failures, guard, ok, select};
use crate::outcome::Failure;
use crate::outcome::failure::say;
use smix_error::{Cause, FailureCode};
use smix_lease::{CleanupAction, Lease, Resource, Row, owners};
use std::process::ExitCode;

pub(super) fn action_kind(a: &CleanupAction) -> &'static str {
    match a {
        CleanupAction::CannotClose { .. } => "unnamed",
        CleanupAction::StopRecording { .. } => "recording",
        CleanupAction::StopRunner { .. } => "runner",
        CleanupAction::StopSupervisor { .. } => "supervisor",
        CleanupAction::StopAndroidRunner { .. } => "androidRunner",
        CleanupAction::StopPortForward { .. } => "portForward",
        CleanupAction::RemoveReversePort { .. } => "reversePort",
        CleanupAction::ShutdownSim { .. } => "booted",
        CleanupAction::RestoreEnvironment { .. } => "environment",
    }
}

pub(crate) async fn run(owner: Option<&str>, dry_run: bool) -> ExitCode {
    let Some(owner) = owner else {
        say(
            Cause::Flow,
            "error: cleanup takes down one owner's resources (--owner <task> or SMIX_OWNER), \
             or the devices left behind (--orphans)",
        );
        return ExitCode::from(2);
    };
    let leases = match smix_capsule::runner::machine_leases() {
        Ok(l) => l,
        Err(e) => {
            // the ledger of this machine could not be read
            say(Cause::Host, &format!("error: {e}"));
            return ExitCode::from(1);
        }
    };
    let (mut taken, mut kept, mut failed) = (0, 0, Failures::default());
    let ids = match crate::ledger_walk::device_ids(&leases) {
        Ok(ids) => ids,
        Err(e) => {
            // the ledger of this machine could not be read
            say(Cause::Host, &format!("error: {e}"));
            return ExitCode::from(1);
        }
    };
    for id in ids {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            crate::ledger_walk::Entry::Lease(lease) => lease,
            crate::ledger_walk::Entry::Absent => continue,
            // a ledger file of this machine's
            crate::ledger_walk::Entry::Unreadable(said) => {
                eprintln!("{said}");
                failed.said("ledger", Some(Cause::Host), said);
                continue;
            }
        };
        let rows = match owners::read(&leases, &id) {
            Ok(rows) => rows,
            // the file of this machine's that says whose the rows are
            Err(e) => {
                let said = format!("{id}: whose rows these are could not be read: {e}");
                eprintln!("{said}");
                failed.said("owners", Some(Cause::Host), said);
                continue;
            }
        };
        if !rows.names().contains(&owner) {
            continue;
        }
        let held = smix_lease::holder::probe_checked(&lease.holder);
        let sel = select(&lease, &rows, owner, held);
        if let Some(why) = &sel.unverified {
            // the process table of this machine did not answer for the holder
            failed.said("holder", Some(Cause::Host), format!("{id}: {why}"));
        }
        let mine = Lease {
            resources: sel.take.into_iter().map(Row::Known).collect(),
            ..(*lease).clone()
        };
        let guard = guard::Guard::new(&leases, &id, &lease);
        let closed = close_owned(&guard, &mine, dry_run, &mut failed);
        taken += closed.closed;
        kept += closed.kept;
        for (kind, why) in &sel.keep {
            kept += 1;
            println!("{id}: left {kind} — {why}");
        }
    }
    let verb = if dry_run { "would close" } else { "closed" };
    let count = failed.count();
    println!("{owner}: {verb} {taken}, left {kept}, failed {count}");
    let Some(party) = failed.first() else {
        return ExitCode::SUCCESS;
    };
    // with --json the lines above are not printed; the steps carry them
    let said = format!(
        "{owner}: {count} resource(s) could not be closed; each is listed in steps \
         with its own cause and words"
    );
    // the first close that did not happen decides, as in every command that
    // fails for several reasons
    match party {
        Some(cause) => Failure::said(cause, FailureCode::DriverError, said),
        None => Failure::unjudged(
            "a typed reason from simctl or adb for what it refused, where the first close \
             failed on a tool that exited in failure and only its words say why",
            FailureCode::DriverError,
            said,
        ),
    }
    .with(crate::error::steps_listed(failed.steps()))
    .print();
    ExitCode::from(1)
}

struct OwnerCloses {
    closed: usize,
    kept: usize,
}

fn close_owned(
    guard: &guard::Guard<'_>,
    mine: &Lease,
    dry_run: bool,
    failed: &mut Failures,
) -> OwnerCloses {
    let id = guard.id;
    let mut closed = 0;
    let mut kept = 0;
    let plan = smix_lease::plan_cleanup(mine);
    for (at, action) in plan.iter().enumerate() {
        let kind = action_kind(action);
        let left = |from, why: &str| {
            let left: &[CleanupAction] = &plan[from..];
            for action in left {
                eprintln!("{id}: left {} — {why}", action_kind(action));
            }
            left.len()
        };
        if dry_run {
            match guard.check(action) {
                Ok(()) => {
                    println!("{id}: would close {kind}");
                    closed += 1;
                    continue;
                }
                Err(guard::Stopped::Scope(why, _)) => kept += left(at, &why),
                Err(guard::Stopped::Lease(why)) => {
                    owner_failed(id, kind, Some(Cause::Host), why, failed)
                }
            }
            break;
        }
        let outcome = match guard.close(action) {
            Ok(outcome) => outcome,
            Err(guard::Stopped::Scope(why, prior_failure)) => {
                if let Some(failure) = prior_failure {
                    owner_failed(
                        id,
                        kind,
                        super::party_of(&failure),
                        failure.to_string(),
                        failed,
                    );
                }
                kept += left(at, &why);
                break;
            }
            Err(guard::Stopped::Lease(why)) => {
                owner_failed(id, kind, Some(Cause::Host), why, failed);
                break;
            }
        };
        match ok(&outcome) {
            Ok(said) => {
                closed += 1;
                println!("{id}: closed {kind} — {said}");
                if let Some(sample) = mine.known_resources().find(|r| owners::kind_of(r) == kind) {
                    match guard.before_forget(std::slice::from_ref(action)) {
                        Ok(()) => {
                            if let Err(e) = forget_closed(guard.leases, id, action, sample) {
                                eprintln!(
                                    "warning: {id}: {kind} closed but still in the ledger: {e}"
                                );
                            }
                        }
                        Err(guard::Stopped::Scope(why, _)) => {
                            eprintln!("{id}: left the {kind} ledger row — {why}");
                            kept += left(at + 1, &why);
                            break;
                        }
                        Err(guard::Stopped::Lease(why)) => {
                            owner_failed(id, kind, Some(Cause::Host), why, failed);
                            break;
                        }
                    }
                }
            }
            Err((party, why)) => {
                owner_failed(id, kind, party, why, failed);
                if let smix_capsule::reconcile::Outcome::Refused(why) = outcome {
                    kept += left(at + 1, &why);
                    break;
                }
            }
        }
    }
    OwnerCloses { closed, kept }
}

fn forget_closed(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    action: &CleanupAction,
    sample: &Resource,
) -> Result<(), smix_lease::store::LeaseError> {
    use smix_lease::store::{drop_resource_kind, drop_reverse, retain_resources};
    match action {
        CleanupAction::RemoveReversePort { device_port, .. } => {
            drop_reverse(leases, id, *device_port)
        }
        CleanupAction::StopPortForward { local_port, proc } => {
            retain_resources(leases, id, |row| {
                !matches!(row, Resource::PortForward { local_port: port, proc: current, .. }
                if port == local_port && current == proc)
            })
        }
        _ => drop_resource_kind(leases, id, sample),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::store::{LeaseDir, read, record_reverse};

    #[test]
    fn forgetting_one_owned_reverse_keeps_other_routes() {
        let directory = tempfile::tempdir().expect("isolated ledger directory");
        let leases = LeaseDir::at(directory.path().join("leases"));
        let serial = "emulator-5964";
        for port in [41003, 41004] {
            record_reverse(&leases, serial, serial, port, port).expect("record reverse route");
        }
        let closed = Resource::ReversePort {
            device_port: 41003,
            host_port: 41003,
            serial: serial.to_owned(),
        };
        let action = CleanupAction::RemoveReversePort {
            serial: serial.to_owned(),
            device_port: 41003,
        };
        forget_closed(&leases, serial, &action, &closed).expect("forget one route");
        let left = read(&leases, serial)
            .expect("read ledger")
            .expect("another route remains");
        assert_eq!(left.resources.len(), 1);
        assert!(matches!(
            left.known_resources().next(),
            Some(Resource::ReversePort {
                device_port: 41004,
                ..
            })
        ));
    }
}

fn owner_failed(
    id: &str,
    kind: &'static str,
    party: Option<Cause>,
    why: String,
    failed: &mut Failures,
) {
    let said = format!("{id}: did not close {kind} — {why}");
    println!("{said}");
    failed.said(kind, party, said);
}

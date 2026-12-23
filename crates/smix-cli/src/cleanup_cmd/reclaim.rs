//! Closing the devices left behind: before a boot, and at a cleanup.

use super::guard::{Guard, Stopped, plan_scope_refusal};
use super::{Failures, idle_limit, left_behind, ok};
use crate::CliError;
use smix_error::Cause;
use smix_lease::owners;

/// Why the devices left behind could not be looked for.
#[derive(Debug)]
pub(crate) enum NotLooked {
    /// `SMIX_IDLE_DEVICE_SECS` is set to something that is no number of seconds.
    Limit(String),
    /// This machine has no place for its ledgers.
    NoLedgers(String),
    /// The ledgers are there and could not be listed.
    Unlisted(String),
    /// The emulator about to be booted was to be looked for in a list adb
    /// did not give.
    EmulatorsUnread(String),
}

impl NotLooked {
    fn said(self) -> String {
        match self {
            NotLooked::Limit(said)
            | NotLooked::NoLedgers(said)
            | NotLooked::Unlisted(said)
            | NotLooked::EmulatorsUnread(said) => said,
        }
    }
}

impl From<NotLooked> for CliError {
    fn from(e: NotLooked) -> Self {
        let cause = match &e {
            // a setting the caller made that is no value of its kind
            NotLooked::Limit(_) => Cause::Flow,
            NotLooked::NoLedgers(_) | NotLooked::Unlisted(_) | NotLooked::EmulatorsUnread(_) => {
                Cause::Host
            }
        };
        CliError::said(cause, e.said())
    }
}

/// Close every device left behind, as a cleanup closes an owner's: the
/// lease's own plan, device last. Says each one, returns those that could
/// not be closed. `boots` is the emulator a boot is about to look for in
/// the same list: when that was not read, nothing more is done.
pub(crate) async fn reclaim(dry_run: bool, boots: Option<&str>) -> Result<Failures, NotLooked> {
    let Some(limit) = idle_limit().map_err(NotLooked::Limit)? else {
        return Ok(Failures::default());
    };
    let leases = smix_capsule::runner::machine_leases().map_err(NotLooked::NoLedgers)?;
    let running = crate::running_devices::Running::listed().await;
    if let (Some(device), Some(why)) = (boots, running.emulators_unread()) {
        let said = crate::device_resolve::running_unread(device, why);
        return Err(NotLooked::EmulatorsUnread(said));
    }
    let now = smix_lease::store::now_rfc3339();
    let mut failed = Failures::default();
    for id in crate::ledger_walk::device_ids(&leases).map_err(NotLooked::Unlisted)? {
        let read = smix_lease::store::read(&leases, &id);
        let lease = match crate::ledger_walk::entry(&leases, &id, read) {
            crate::ledger_walk::Entry::Lease(lease) => lease,
            crate::ledger_walk::Entry::Absent => continue,
            // a ledger file of this machine's
            crate::ledger_walk::Entry::Unreadable(said) => {
                failed.add(Some(Cause::Host));
                eprintln!("could not reclaim {id}: {said}");
                continue;
            }
        };
        let held = smix_lease::holder::probe_checked(&lease.holder);
        let idle = match running.if_running(&id, left_behind(&lease, true, held, &now, limit)) {
            Ok(Some(idle)) => idle,
            Ok(None) => continue,
            Err(why) => {
                failed.add(match &why {
                    // the process table of this machine did not answer for the holder
                    // or for the emulator
                    crate::running_devices::IfRunning::Would(_)
                    | crate::running_devices::IfRunning::Process(_) => Some(Cause::Host),
                    crate::running_devices::IfRunning::NotRead(list) => list.party(),
                });
                eprintln!("could not reclaim {id}: {why}");
                continue;
            }
        };
        let whose = match owners::read(&leases, &id) {
            Ok(o) => o
                .names()
                .first()
                .map_or("no owner".into(), |n| (*n).to_string()),
            Err(e) => format!("owner unreadable ({e})"),
        };
        let idle = if idle < 120 {
            format!("{idle} s")
        } else {
            format!("{} min", idle / 60)
        };
        let what = format!("{id} ({whose}), idle {idle} with nobody holding it");
        let plan = smix_lease::plan_cleanup(&lease);
        if dry_run {
            match plan_scope_refusal(&id, &plan) {
                Some(why) => eprintln!("left {what}: {why}"),
                None => println!("would reclaim {what}"),
            }
            continue;
        }
        let guard = Guard::new(&leases, &id, &lease);
        let (outcomes, scope) = guard.execute(&plan);
        let bad: Vec<(Option<Cause>, String)> =
            outcomes.iter().filter_map(|o| ok(o).err()).collect();
        if let Some(why) = &scope {
            eprintln!("left {what}: {why}");
        }
        if let Some((party, _)) = bad.first() {
            failed.add(*party);
            let said: Vec<&str> = bad.iter().map(|(_, said)| said.as_str()).collect();
            eprintln!("could not reclaim {what}: {}", said.join("; "));
        } else if scope.is_none() && !plan.is_empty() {
            match guard.before_forget(&plan) {
                Ok(()) => match smix_capsule::runner::forget_after_cleanup(&leases, &id, &lease) {
                    Ok(true) => eprintln!("reclaimed {what}"),
                    Ok(false) => eprintln!("left {what}'s replacement ledger"),
                    Err(e) => eprintln!("warning: {id} was reclaimed and its ledger stays: {e}"),
                },
                Err(Stopped::Scope(why, _)) => eprintln!("left {what}'s ledger: {why}"),
                Err(Stopped::Lease(why)) => {
                    failed.add(Some(Cause::Host));
                    eprintln!("could not forget {what}'s ledger: {why}");
                }
            }
        }
    }
    Ok(failed)
}

/// The same, with what stopped the look judged.
pub(crate) async fn reclaim_left_behind(dry_run: bool) -> Result<Failures, CliError> {
    reclaim(dry_run, None).await.map_err(CliError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_that_was_stopped_is_the_caller_s_setting_or_the_machine_s_ledgers() {
        let cases = [
            (NotLooked::Limit("a".into()), Cause::Flow),
            (NotLooked::NoLedgers("b".into()), Cause::Host),
            (NotLooked::Unlisted("c".into()), Cause::Host),
            (NotLooked::EmulatorsUnread("d".into()), Cause::Host),
        ];
        assert_eq!(cases.len(), 4);
        for ((e, cause), said) in cases.into_iter().zip(["a", "b", "c", "d"]) {
            let judged = CliError::from(e);
            assert_eq!(judged.whose(), cause);
            assert_eq!(judged.to_string(), said);
        }
    }
}

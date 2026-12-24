//! `smix lease status | reconcile | prune` — the ledger, said out loud.
//!
//! The ledger exists so that a session killed without a graceful path
//! gets one at the next startup. That only helps if a person can see what
//! it thinks: a mechanism that silently decides which processes to signal
//! is one nobody can trust or debug. These three verbs are that window.

use crate::device_in_use::EXIT_CODE as HELD;
pub use crate::lease_action::LeaseAction;
pub use crate::lease_words::{describe, divergence_note, held_by_json};
use smix_lease::store::{CheckoutLedgers, LeaseDir, LedgerDivergence};
use smix_lease::{Admission, store};
use std::path::{Path, PathBuf};

mod clear;
mod divergence;
pub(crate) use divergence::Divergences;
mod read_back;
mod reconcile;
use reconcile::*;
mod runner_rows;
mod upkeep;
use runner_rows::*;
use upkeep::*;

/// Run the subcommand.
///
/// `leases` is this machine's ledger directory — the ledgers stopped
/// being a property of the tree you are standing in.
pub async fn run(leases: &LeaseDir, action: LeaseAction) -> Result<u8, crate::CliError> {
    let diverged = Divergences::read(leases);
    match action {
        // the scope verbs are answered by `scope_lease::run` before this
        LeaseAction::Status { scope: Some(_), .. }
        | LeaseAction::Release { scope: Some(_), .. }
        | LeaseAction::Acquire(_)
        | LeaseAction::Renew { .. }
        | LeaseAction::Scope { .. } => unreachable!("routed to scope_lease::run"),
        LeaseAction::Status {
            device: Some(device),
            json: true,
            ..
        } => {
            let udid = crate::resolve_device(&device)?;
            let lease = store::read(leases, &udid).map_err(to_cli_error)?;
            let path = store::lease_path(leases, &udid).map_err(to_cli_error)?;
            let facts = store::collect_facts(leases, &udid).map_err(to_cli_error)?;
            let held_by = held_by_json(&smix_lease::assess(&facts));
            crate::outcome::print_read_compact(
                true,
                &crate::outcome::fields!({ "device": udid, "path": path, "lease": lease, "heldBy": held_by }),
            );
        }
        LeaseAction::Status {
            device: Some(device),
            json: false,
            ..
        } => {
            let udid = crate::resolve_device(&device)?;
            let facts = store::collect_facts(leases, &udid).map_err(to_cli_error)?;
            let admission = smix_lease::assess(&facts);
            println!("{}", describe(&udid, &admission));
            if let Some(held) = &facts.existing {
                for r in &held.lease.resources {
                    println!("  open: {r:?}");
                }
            }
            if let Admission::Reclaimable { cleanup, .. } = &admission {
                for a in cleanup {
                    println!("  owed: {a:?}");
                }
                println!("run `smix lease reconcile --device {device}` to close them");
            }
            diverged.say(leases, Some(&udid));
        }
        LeaseAction::Reconcile { device } => {
            return reconcile(leases, &diverged.rows, &diverged.checkout, device);
        }
        LeaseAction::Claim { device, reason } => return claim(leases, &device, &reason),
        LeaseAction::Clear { device } => return clear::clear(leases, &device).await,
        LeaseAction::Release {
            device: Some(device),
            ..
        } => release(leases, &device)?,
        LeaseAction::Status { device: None, .. } | LeaseAction::Release { device: None, .. } => {
            unreachable!("clap requires a device or --scope")
        }
        LeaseAction::Migrate { from, dry_run } => migrate_both(leases, &from, dry_run)?,
        LeaseAction::Prune { dry_run, device } => {
            let pruned = prune(leases, dry_run, device.as_deref()).await?;
            read_back::pruned(leases, dry_run, &pruned);
        }
        LeaseAction::History { json } => crate::departures::print_history(leases, json)?,
    }
    Ok(0)
}

/// Answer for a device this machine did not boot. Admission first: a
/// claim over somebody's live session would be an escape hatch.
fn claim(leases: &LeaseDir, device: &str, reason: &str) -> Result<u8, crate::CliError> {
    let udid = crate::resolve_device(device)?;
    let facts = store::collect_facts(leases, &udid).map_err(to_cli_error)?;
    if let Admission::Denied(c) = smix_lease::assess(&facts) {
        println!(
            "{udid}: held by pid {} ({}) since {} — not a device to claim",
            c.holder.pid,
            smix_lease::store::redacted(&c.holder.cmd),
            c.acquired_at
        );
        return Ok(HELD);
    }
    if facts.existing.as_ref().is_some_and(|h| {
        h.lease
            .known_resources()
            .any(|r| matches!(r, smix_lease::Resource::Booted { by_us: true }))
    }) {
        println!("{udid}: smix booted this one — it is already answered for");
        read_back::claim_not_needed(&udid);
        return Ok(0);
    }
    store::record_claim(leases, &udid, reason).map_err(to_cli_error)?;
    crate::fence::log_exception("lease claim", &udid, reason);
    println!(
        "{udid}: claimed. Yours to drive; not yours to shut down, because \
         nothing here booted it. `smix lease release --device {udid}` ends it, and so \
         does the device going off."
    );
    read_back::claimed(leases, &udid, reason);
    Ok(0)
}

/// Give up a claim, leaving every other row alone.
fn release(leases: &LeaseDir, device: &str) -> Result<(), crate::CliError> {
    let udid = crate::resolve_device(device)?;
    let had = store::read(leases, &udid)
        .map_err(to_cli_error)?
        .is_some_and(|l| {
            l.known_resources()
                .any(|r| matches!(r, smix_lease::Resource::Claimed { .. }))
        });
    if !had {
        println!("{udid}: no claim here to release");
        read_back::released(leases, &udid);
        return Ok(());
    }
    store::drop_resource_kind(
        leases,
        &udid,
        &smix_lease::Resource::Claimed {
            at: String::new(),
            reason: None,
        },
    )
    .map_err(to_cli_error)?;
    println!("{udid}: claim released");
    read_back::released(leases, &udid);
    Ok(())
}

/// What prune needs from a presence: on, off, or unknown.
fn is_on(p: &smix_lease::vanish::Presence) -> Option<bool> {
    use smix_lease::vanish::Presence;
    match p {
        Presence::Present => Some(true),
        Presence::Gone { .. } => Some(false),
        Presence::CannotTell => None,
    }
}

fn to_cli_error(e: store::LeaseError) -> crate::CliError {
    crate::CliError::host(e.to_string())
}

#[cfg(test)]
mod tests;

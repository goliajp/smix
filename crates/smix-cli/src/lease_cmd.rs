//! `smix lease list | status | reconcile` — the ledger, said out loud.
//!
//! The ledger exists so that a session killed without a graceful path
//! gets one at the next startup. That only helps if a person can see what
//! it thinks: a mechanism that silently decides which processes to signal
//! is one nobody can trust or debug. These three verbs are that window.

pub use crate::lease_action::LeaseAction;
pub use crate::lease_words::{describe, divergence_note, held_by_json};
use smix_lease::store::{CheckoutLedgers, LeaseDir, LedgerDivergence};
use smix_lease::{Admission, store};
use std::path::{Path, PathBuf};

mod reconcile;
use reconcile::*;
mod upkeep;
use upkeep::*;

/// Run the subcommand.
///
/// `leases` is this machine's ledger directory — the ledgers stopped
/// being a property of the tree you are standing in.
pub async fn run(leases: &LeaseDir, action: LeaseAction) -> Result<u8, crate::CliError> {
    // what the tree underfoot still holds, read only to say when it
    // disagrees: a tree's book is written by whatever smix it last ran
    let checkout = std::env::current_dir()
        .ok()
        .and_then(|cwd| CheckoutLedgers::discover(&cwd));
    let divergences: Vec<LedgerDivergence> = match &checkout {
        // a comparison that could not be made is said, and does not stop
        // the verb asked for: some of them are how a broken ledger is fixed
        Some(c) => store::survey(leases, c).unwrap_or_else(|e| {
            eprintln!("warning: {c} could not be compared with {leases}: {e}");
            Vec::new()
        }),
        None => Vec::new(),
    };
    let say_divergences = |only: Option<&str>| {
        let Some(c) = &checkout else { return };
        let rows: Vec<&LedgerDivergence> = divergences
            .iter()
            .filter(|d| only.is_none_or(|id| d.device_id() == id))
            .collect();
        if rows.is_empty() {
            return;
        }
        let tree = c
            .path()
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap_or(c.path());
        eprintln!();
        for d in rows {
            let written = c
                .ledger_path(d.device_id())
                .ok()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    chrono::DateTime::<chrono::Local>::from(t)
                        .format("%Y-%m-%d %H:%M:%S %:z")
                        .to_string()
                });
            eprintln!(
                "{}",
                divergence_note(
                    d,
                    &c.to_string(),
                    tree,
                    &leases.to_string(),
                    written.as_deref()
                )
            );
        }
    };
    match action {
        LeaseAction::List => {
            let ids = leases.device_ids().map_err(to_cli_error)?;
            if ids.is_empty() {
                println!("no device ledgers under {leases}");
                // not a return: a tree may hold the only record of a device
                say_divergences(None);
                return Ok(0);
            }
            for id in ids {
                let facts = store::collect_facts(leases, &id).map_err(to_cli_error)?;
                println!("{}", describe(&id, &smix_lease::assess(&facts)));
            }
            say_divergences(None);
        }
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
            println!(
                "{}",
                serde_json::json!({ "device": udid, "path": path, "lease": lease, "heldBy": held_by })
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
            say_divergences(Some(&udid));
        }
        LeaseAction::Reconcile { device } => {
            return reconcile(leases, &divergences, &checkout, device);
        }
        LeaseAction::Claim { device, reason } => return claim(leases, &device, &reason),
        LeaseAction::Release {
            device: Some(device),
            ..
        } => release(leases, &device)?,
        LeaseAction::Status { device: None, .. } | LeaseAction::Release { device: None, .. } => {
            unreachable!("clap requires a device or --scope")
        }
        LeaseAction::Owner { device } => return owner(leases, &device),
        LeaseAction::Migrate { from, dry_run } => {
            migrate(leases, &from, dry_run)?;
            crate::registry_migrate::migrate(&from, dry_run)?;
        }
        LeaseAction::Prune { dry_run, device } => prune(leases, dry_run, device.as_deref()).await?,
        LeaseAction::History { json } => crate::departures::print_history(leases, json)?,
    }
    Ok(0)
}

/// Who booted this device, in one line and an exit code. An unknown name
/// is a `1` (the question could not be asked), not a `3` (nobody booted it).
fn owner(leases: &LeaseDir, device: &str) -> Result<u8, crate::CliError> {
    let udid = crate::resolve_device(device)?;
    // whoever booted it, a scope somebody else holds keeps this command off it
    if let Some(why) = crate::scope_lease::refusal(std::slice::from_ref(&udid)) {
        println!("{udid}: {why}");
        return Ok(4);
    }
    let facts = store::collect_facts(leases, &udid).map_err(to_cli_error)?;
    let Some(held) = &facts.existing else {
        println!("{udid}: no ledger — nothing here booted it");
        return Ok(3);
    };
    let booted_by_us = held
        .lease
        .known_resources()
        .any(|r| matches!(r, smix_lease::Resource::Booted { by_us: true }));
    let claimed_at = held.lease.known_resources().find_map(|r| match r {
        smix_lease::Resource::Claimed { at, .. } => Some(at.clone()),
        _ => None,
    });
    if !booted_by_us && claimed_at.is_none() {
        println!(
            "{udid}: a ledger exists (holder pid {}) but no row says smix booted \
             or claimed it",
            held.lease.holder.pid
        );
        return Ok(3);
    }
    let alive = held.holder.pid_exists && held.holder.identity_matches;
    // Both answer 0 and the sentence says which. A caller acting on the
    // code gets the entitlement it asked about — may I drive this — and
    // one that needs the stricter question reads the words, because a
    // claim is deliberately not a licence to switch the device off.
    if booted_by_us {
        println!(
            "{udid}: booted by smix — holder pid {} ({}), {}",
            held.lease.holder.pid,
            smix_lease::store::redacted(&held.lease.holder.cmd),
            if alive { "still running" } else { "exited" }
        );
    } else {
        println!(
            "{udid}: claimed at {} — holder pid {} ({}), {}. Nothing here booted \
             it, so it is this machine's to drive and not to shut down.",
            claimed_at.unwrap_or_default(),
            held.lease.holder.pid,
            smix_lease::store::redacted(&held.lease.holder.cmd),
            if alive { "still running" } else { "exited" }
        );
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
        return Ok(3);
    }
    if facts.existing.as_ref().is_some_and(|h| {
        h.lease
            .known_resources()
            .any(|r| matches!(r, smix_lease::Resource::Booted { by_us: true }))
    }) {
        println!("{udid}: smix booted this one — it is already answered for");
        return Ok(0);
    }
    store::record_claim(leases, &udid, reason).map_err(to_cli_error)?;
    crate::fence::log_exception("lease claim", &udid, reason);
    println!(
        "{udid}: claimed. Yours to drive; not yours to shut down, because \
         nothing here booted it. `smix lease release --device {udid}` ends it, and so \
         does the device going off."
    );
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
    crate::CliError::Other(e.to_string())
}

#[cfg(test)]
mod tests;

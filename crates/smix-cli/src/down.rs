//! `smix down` — one-shot teardown of every smix-owned residual process.
//!
//! Scope discipline: kills only processes identifiable as smix's by
//! command text, and shuts down only sims registered in
//! the registered devices, one UDID at a time — never a global verb that
//! would hit sims other projects are using.

use crate::teardown_gate::{
    Teardown, held_by_another, read_books, teardown_verdict, unreadable_refusal,
};
use smix_simctl::SimctlClient;
use smix_simctl::registry::SimRegistry;
use std::collections::BTreeMap;
use std::path::Path;

mod residue;
mod sweep;
use residue::residue_report;
use sweep::*;
pub(crate) use sweep::{Left, left_open};

type Books = BTreeMap<String, Result<smix_lease::Facts, smix_lease::store::LeaseError>>;

fn pkill(sig: &str, pattern: &str, label: &str) -> bool {
    let hit = std::process::Command::new("pkill")
        .args([sig, "-f", pattern])
        .stdout(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if hit {
        println!("  {sig} {label}");
    }
    hit
}

fn scope_refusal(id: &str) -> Option<String> {
    crate::scope_lease::refusal(&[id.to_string()])
}

fn device_refusal(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
) -> Result<Option<String>, String> {
    if let Some(why) = scope_refusal(id) {
        return Ok(Some(why));
    }
    smix_lease::holder::foreign_holder(leases, id)
        .map(|holder| {
            holder.map(|holder| {
                format!(
                    "held by pid {} ({}) — still alive",
                    holder.pid,
                    smix_lease::store::redacted(&holder.cmd)
                )
            })
        })
        .map_err(|u| u.refusal("`smix down`"))
}

fn may_act(leases: &smix_lease::store::LeaseDir, id: &str, problems: &mut Vec<String>) -> bool {
    match device_refusal(leases, id) {
        Ok(None) => true,
        Ok(Some(why)) => {
            println!("  {id}: left alone — {why}");
            false
        }
        Err(why) => {
            report_problem(problems, why);
            false
        }
    }
}

fn changed_holder(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    expected: &smix_lease::Lease,
) -> Option<String> {
    match smix_lease::store::read(leases, id) {
        Ok(Some(current)) if !same_lease(&current, expected) => Some(format!(
            "{id}: the ledger holder changed to pid {} ({})",
            current.holder.pid,
            smix_lease::store::redacted(&current.holder.cmd)
        )),
        Ok(_) => None,
        Err(e) => Some(unreadable_refusal(leases, id, &e)),
    }
}

fn same_lease(current: &smix_lease::Lease, expected: &smix_lease::Lease) -> bool {
    current.device_id.eq_ignore_ascii_case(&expected.device_id)
        && current.holder == expected.holder
        && current.acquired_at == expected.acquired_at
}

fn report_problem(problems: &mut Vec<String>, why: String) {
    if !problems.contains(&why) {
        problems.push(why);
    }
}

/// Close the resources recorded by each inactive device ledger.
fn settle_ledgers(leases: &smix_lease::store::LeaseDir, books: &Books, problems: &mut Vec<String>) {
    let mut any = false;
    for (id, facts) in books {
        let held = match facts {
            Ok(f) => match &f.existing {
                Some(held) => held,
                None => continue,
            },
            Err(e) => {
                any = true;
                if let Some(why) = scope_refusal(id) {
                    println!("  {id}: left alone — {why}");
                } else {
                    eprintln!("  {id}: ledger unreadable: {e}");
                    problems.push(unreadable_refusal(leases, id, e));
                }
                continue;
            }
        };
        any = true;
        if !may_act(leases, id, problems) {
            continue;
        }
        if let Some(pid) = held_by_another(held) {
            println!(
                "  {id}: held by pid {pid} ({}) — still alive, left alone",
                smix_lease::store::redacted(&held.lease.holder.cmd)
            );
            continue;
        }
        settle_ledger(leases, id, &held.lease, problems);
    }
    if !any {
        println!("  no device ledgers");
    }
}

fn settle_ledger(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    lease: &smix_lease::Lease,
    problems: &mut Vec<String>,
) {
    use smix_capsule::reconcile::{Outcome, execute_guarded_action_for, execute_with};

    let cleanup = smix_lease::plan_cleanup(lease);
    if cleanup.is_empty() {
        println!("  {id}: nothing owed");
    }
    let left_alone = std::cell::Cell::new(false);
    let outcomes = execute_with(&cleanup, |action| {
        let authorize = |actual: &str| cleanup_refusal(leases, id, lease, actual, &left_alone);
        let before_action = |actual: &str| {
            authorize(actual).or_else(|| {
                if matches!(action, smix_lease::CleanupAction::ShutdownSim { .. }) {
                    return boot_row_refusal(leases, id, lease);
                }
                None
            })
        };
        match before_action(id) {
            Some(why) => Outcome::Refused(why),
            None => execute_guarded_action_for(action, id, &before_action),
        }
    });
    let all_clean = outcomes.iter().all(Outcome::is_clean);
    for outcome in &outcomes {
        println!("  {id}: {}", outcome.line());
        if let Outcome::Refused(line) = outcome
            && !left_alone.get()
        {
            report_problem(problems, line.clone());
        }
    }
    if left_alone.get() {
        println!("  {id}: left alone — ledger kept");
    } else if all_clean {
        if !may_act(leases, id, problems) {
            return;
        }
        if let Some(why) = changed_holder(leases, id, lease) {
            report_problem(problems, why);
            return;
        }
        match smix_capsule::runner::forget_after_cleanup(leases, id, lease) {
            Ok(true) => {}
            Ok(false) => report_problem(problems, format!("{id}: replacement ledger kept")),
            Err(e) => eprintln!("  {id}: ledger not updated: {e}"),
        }
    } else {
        println!("  {id}: some closes failed — ledger kept so they stay visible");
    }
}

fn cleanup_refusal(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    lease: &smix_lease::Lease,
    actual: &str,
    left_alone: &std::cell::Cell<bool>,
) -> Option<String> {
    if !lease.device_id.eq_ignore_ascii_case(id) {
        return Some(format!(
            "{id}: the ledger records device {}",
            lease.device_id
        ));
    }
    if !actual.eq_ignore_ascii_case(id) {
        return Some(format!(
            "{id}: the port now leads to {actual}, not the ledger device {id}"
        ));
    }
    match device_refusal(leases, id) {
        Ok(None) => changed_holder(leases, id, lease),
        Ok(Some(why)) => {
            left_alone.set(true);
            Some(why)
        }
        Err(why) => Some(why),
    }
}

fn boot_row_refusal(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
    expected: &smix_lease::Lease,
) -> Option<String> {
    match smix_lease::store::read(leases, id) {
        Ok(Some(current))
            if same_lease(&current, expected) && smix_lease::may_shut_down(Some(&current)) =>
        {
            None
        }
        Ok(_) => Some(format!(
            "{id}: the boot row or its lease changed after enumeration"
        )),
        Err(e) => Some(unreadable_refusal(leases, id, &e)),
    }
}

/// Step 2 asks about the device the port actually resolves to.
fn runner_step(leases: &smix_lease::store::LeaseDir, port: u16, problems: &mut Vec<String>) {
    let unreadable = std::cell::RefCell::new(Vec::new());
    let result =
        smix_capsule::runner::down_guarded(port, &|udid| match device_refusal(leases, udid) {
            Ok(None) => None,
            Ok(Some(why)) => {
                eprintln!("  runner on port {port}, {udid}, left alone — {why}");
                Some(why)
            }
            Err(why) => {
                unreadable.borrow_mut().push(why.clone());
                Some(why)
            }
        });
    for why in unreadable.into_inner() {
        report_problem(problems, why);
    }
    if let Err(e) = result {
        problems.push(format!("runner on port {port}: {e}"));
    }
}

/// Run the full sweep. Returns Err with the residue list if smix-shaped
/// processes this sweep answers for survive.
pub async fn run(root: &Path, runner_port: u16) -> Result<(), crate::CliError> {
    // no home for this machine's ledgers
    let leases = smix_capsule::runner::machine_leases().map_err(crate::CliError::host)?;
    // Every device this machine has registered, not this tree's copy of
    // the list. Which devices to *consider* and which this workspace may
    // turn off are separate questions, and the second one is answered
    // by the boot ledger — so widening the first only widens what gets
    // looked at. Narrowing it is what let a device booted from here
    // survive a teardown run from a sibling checkout.
    let smix_dir = root.join(".smix");
    let reg = {
        let merged = SimRegistry::open_all(root);
        (!merged.registry.sims().is_empty()).then_some(merged.registry)
    };
    let registered = reg
        .iter()
        .flat_map(|r| r.sims().values().map(|s| s.udid.clone()));
    // use one ownership snapshot to choose candidates, then recheck before acting
    let books =
        read_books(&leases, registered.collect::<Vec<_>>()).map_err(crate::CliError::host)?;
    let mut problems: Vec<String> = Vec::new();

    println!("=== 1. device ledgers (close what we opened) ===");
    settle_ledgers(&leases, &books, &mut problems);

    println!("=== 2. XCUITest runner ===");
    runner_step(&leases, runner_port, &mut problems);

    println!("=== 3. web demo stack ===");
    pkill("-TERM", "smix/web/node_modules/.bin/vite", "vite");
    pkill("-TERM", "smix-demo-target/debug/smix-server", "smix-server");

    sweep_recorders(&reg, &books, &leases, &mut problems);

    shutdown_registered(&reg, &books, &leases, &mut problems, &smix_dir).await?;

    residue_report(&reg, &books, &leases, &mut problems)
}

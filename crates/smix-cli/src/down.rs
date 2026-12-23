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

mod held;
mod residue;
mod settle;
mod sweep;
use held::Skip;
use residue::residue_report;
use settle::{Pending, settle_ledger};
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
    report_device_refusal(id, device_refusal(leases, id), problems)
}

fn report_device_refusal(
    id: &str,
    refusal: Result<Option<String>, String>,
    problems: &mut Vec<String>,
) -> bool {
    match refusal {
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
fn settle_ledgers<'a>(
    leases: &smix_lease::store::LeaseDir,
    books: &'a Books,
    problems: &mut Vec<String>,
    skip: &mut Skip,
) -> Vec<Pending<'a>> {
    let mut any = false;
    let mut pending = Vec::new();
    for (id, facts) in books {
        if skip.why(id).is_some() {
            continue;
        }
        let held = match facts {
            Ok(f) => match &f.existing {
                Some(held) => held,
                None => continue,
            },
            Err(e) => {
                any = true;
                skip.add_device(id);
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
        if !may_settle_ledger(id, held, device_refusal(leases, id), problems, skip) {
            continue;
        }
        if let Some(plan) = settle_ledger(leases, id, &held.lease, problems, skip) {
            pending.push(plan);
        }
    }
    if !any {
        println!("  no device ledgers");
    }
    pending
}

fn may_settle_ledger(
    id: &str,
    held: &smix_lease::Held,
    refusal: Result<Option<String>, String>,
    problems: &mut Vec<String>,
    skip: &mut Skip,
) -> bool {
    if let Ok(Some(why)) | Err(why) = &refusal {
        skip.add_reason(id, why.clone());
        return report_device_refusal(id, refusal, problems);
    }
    if let Some(pid) = held_by_another(held) {
        let why = format!(
            "held by pid {pid} ({}) — still alive",
            smix_lease::store::redacted(&held.lease.holder.cmd)
        );
        println!("  {id}: {why}, left alone");
        skip.add_reason(id, why);
        return false;
    }
    true
}

/// Step 2 asks about the device the port actually resolves to. A refusal
/// prevents the pending shutdowns and later sweep from acting on its device.
fn runner_step(
    leases: &smix_lease::store::LeaseDir,
    port: u16,
    problems: &mut Vec<String>,
    skip: &mut Skip,
) {
    runner_step_with(
        port,
        problems,
        skip,
        |id| device_refusal(leases, id),
        |refuse| smix_capsule::runner::down_guarded(port, refuse),
    );
}

fn runner_step_with(
    port: u16,
    problems: &mut Vec<String>,
    skip: &mut Skip,
    device_refusal: impl Fn(&str) -> Result<Option<String>, String>,
    down: impl FnOnce(
        &dyn Fn(&str) -> Option<String>,
    ) -> Result<(), smix_capsule::holder_gate::DownError>,
) {
    let unreadable = std::cell::RefCell::new(Vec::new());
    let skip = std::cell::RefCell::new(skip);
    let result = down(&|udid| {
        if let Some(why) = skip.borrow().why(udid) {
            eprintln!("  runner on port {port}, {udid}, left alone — {why}");
            return Some(why);
        }
        match device_refusal(udid) {
            Ok(None) => None,
            Ok(Some(why)) => {
                skip.borrow_mut().add_device(udid);
                eprintln!("  runner on port {port}, {udid}, left alone — {why}");
                Some(why)
            }
            Err(why) => {
                skip.borrow_mut().add_device(udid);
                unreadable.borrow_mut().push(why.clone());
                Some(why)
            }
        }
    });
    for why in unreadable.into_inner() {
        report_problem(problems, why);
    }
    if let Err(e) = result {
        skip.into_inner().add(&e);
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
    let mut skip = Skip::default();

    println!("=== 1. device ledgers (close what we opened) ===");
    let pending = settle_ledgers(&leases, &books, &mut problems, &mut skip);

    println!("=== 2. XCUITest runner ===");
    runner_step(&leases, runner_port, &mut problems, &mut skip);
    for plan in pending {
        plan.resume(&leases, &mut problems, &mut skip);
    }

    println!("=== 3. web demo stack ===");
    pkill("-TERM", "smix/web/node_modules/.bin/vite", "vite");
    pkill("-TERM", "smix-demo-target/debug/smix-server", "smix-server");

    sweep_recorders(&reg, &books, &leases, &mut problems, &skip);

    shutdown_registered(&reg, &books, &leases, &mut problems, &smix_dir, &skip).await?;

    residue_report(&reg, &books, &leases, &mut problems, &skip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_capsule::shutdown_gate::HolderVerdict;

    #[test]
    fn the_final_sweep_leaves_a_device_whose_initial_holder_released_it() {
        let id = "0F0F0F0F-AAAA-BBBB-CCCC-000000000001";
        let mut snapshot = smix_lease::Held {
            lease: smix_lease::Lease {
                device_id: id.into(),
                holder: smix_lease::ProcIdentity {
                    pid: std::process::id().wrapping_add(1),
                    started_at: "Tue Dec 15 09:00:00 2026".into(),
                    cmd: "lease holder fixture".into(),
                },
                acquired_at: "2026-12-15T00:00:00Z".into(),
                heartbeat_at: "2026-12-15T00:00:00Z".into(),
                resources: Vec::new(),
            },
            holder: smix_lease::HolderProbe {
                pid_exists: true,
                identity_matches: true,
            },
            any_resource_alive: false,
        };
        let mut problems = Vec::new();
        let mut skip = Skip::default();
        assert!(!may_settle_ledger(
            id,
            &snapshot,
            Ok(None),
            &mut problems,
            &mut skip
        ));

        snapshot.holder.pid_exists = false;
        snapshot.holder.identity_matches = false;
        let mut fresh_sweep = Skip::default();
        assert!(may_settle_ledger(
            id,
            &snapshot,
            Ok(None),
            &mut problems,
            &mut fresh_sweep
        ));
        let no_session = |_: &str| HolderVerdict::Proceed;
        assert!(held::shutdown_permitted(
            true,
            "test-sim",
            id,
            &fresh_sweep,
            &no_session,
            &mut problems
        ));
        assert!(!held::shutdown_permitted(
            true,
            "test-sim",
            id,
            &skip,
            &no_session,
            &mut problems
        ));
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn callback_refusals_survive_a_successful_runner_step() {
        let mut problems = Vec::new();
        let mut skip = Skip::default();
        runner_step_with(
            22096,
            &mut problems,
            &mut skip,
            |id| match id {
                "HELD" => Ok(Some("pid 4100 holds the lease".into())),
                "UNREAD" => Err("its lease could not be read".into()),
                "FREE" => Ok(None),
                _ => panic!("unexpected device {id}"),
            },
            |refuse| {
                assert!(refuse("HELD").is_some());
                assert!(refuse("UNREAD").is_some());
                assert!(refuse("FREE").is_none());
                Ok(())
            },
        );
        assert!(skip.why("HELD").is_some());
        assert!(skip.why("UNREAD").is_some());
        assert!(skip.why("FREE").is_none());
        assert_eq!(problems, ["its lease could not be read"]);
    }
}

use super::*;
use crate::cleanup_cmd::guard::{Guard, Stopped};

pub(super) fn reconcile(
    leases: &LeaseDir,
    divergences: &[LedgerDivergence],
    checkout: &Option<CheckoutLedgers>,
    device: String,
) -> Result<u8, crate::CliError> {
    let udid = crate::resolve_device(&device)?;
    // A device the two books disagree about is not settled here.
    //
    // Reconcile acts: it stops runners and shuts simulators
    // down. The machine ledger is the only thing it reads, and
    // while a tree holds a different record for the same device
    // the machine's may be the older of the two. That is not a
    // guess about this machine — for ninety-one minutes on
    // 2026-08-11 the machine ledger read "abandoned, 2 close(s)
    // owed" for a simulator whose runner, recorded only in
    // `qualcomm/insight`, was alive and serving on port 22087.
    // Acting then would have killed it.
    //
    // Refusing costs a wait. `lease migrate` is the way out, and
    // it refuses in its own turn when both books name a live
    // holder rather than choosing between two people's work.
    if let Some(d) = divergences.iter().find(|d| d.device_id() == udid) {
        let c = checkout
            .as_ref()
            .expect("a divergence implies a checkout book");
        let tree = c
            .path()
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap_or(c.path());
        eprintln!("{udid}: not settling — {c} has a different record for it.");
        if let LedgerDivergence::Disagrees { detail, .. } = d {
            eprintln!("  {detail}");
        }
        eprintln!(
            "  Settling from one book while the other says otherwise is how a \
                     live session gets torn down. Reconcile them first:"
        );
        eprintln!("    smix lease migrate --from {}", tree.display());
        // two ledgers of this machine disagree
        crate::outcome::Failure::said(
            smix_error::Cause::Host,
            smix_error::FailureCode::DriverError,
            format!(
                "{udid}: not settling — {c} has a different record for it; reconcile them \
                 first with smix lease migrate --from {}",
                tree.display()
            ),
        )
        .print();
        return Ok(1);
    }
    let facts = store::collect_facts(leases, &udid).map_err(to_cli_error)?;
    match smix_lease::assess(&facts) {
        Admission::Granted => println!("{udid}: nothing to settle"),
        // Nothing to settle: the next command that wants the
        // device will adopt this lease in passing. Reconcile
        // closes abandoned things, and a serving runner is not
        // abandoned — it is waiting.
        a @ Admission::Adoptable => {
            println!("{}", describe(&udid, &a));
        }
        // A live session is not ours to end, and a command that
        // quietly ended one would make every other command in
        // this tool unsafe to run next to somebody's work.
        a @ Admission::Denied(_) => {
            println!("{}", describe(&udid, &a));
            println!("not touching it — a live session is not this command's to end");
        }
        Admission::Reclaimable { cleanup, reason } => {
            println!(
                "{}",
                describe(
                    &udid,
                    &Admission::Reclaimable {
                        cleanup: cleanup.clone(),
                        reason,
                    }
                )
            );
            let original = &facts
                .existing
                .as_ref()
                .expect("a reclaimable lease exists")
                .lease;
            let guard = Guard::new(leases, &udid, original);
            let (outcomes, scoped) = guard.execute(&cleanup);
            for o in &outcomes {
                println!("  {}", o.line());
            }
            if let Some(why) = scoped {
                let mut report = why;
                for outcome in outcomes.iter().filter(|outcome| !outcome.is_clean()) {
                    report.push_str("\nEarlier close failed: ");
                    report.push_str(&outcome.line());
                }
                return Ok(scope_held(&report));
            }
            if !cleanup.is_empty() && outcomes.iter().all(|o| o.is_clean()) {
                match guard.before_forget(&cleanup) {
                    Ok(()) => {
                        if smix_capsule::runner::forget_after_cleanup(leases, &udid, original)
                            .map_err(crate::CliError::host)?
                        {
                            println!("{udid}: settled, ledger cleared");
                        } else {
                            println!("{udid}: replacement ledger kept");
                        }
                    }
                    Err(Stopped::Scope(why, _)) => return Ok(scope_held(&why)),
                    Err(Stopped::Lease(why)) => println!("{udid}: ledger kept — {why}"),
                }
            } else {
                // Keeping the ledger is the point: the next
                // command must still see what did not close.
                println!("{udid}: some closes failed — ledger kept so they stay visible");
            }
        }
    }
    read_back::reconciled(leases, &udid);
    Ok(0)
}

fn scope_held(why: &str) -> u8 {
    crate::outcome::failure::say(smix_error::Cause::Host, &format!("error: {why}"));
    crate::device_in_use::EXIT_CODE
}

//! `smix runner list` — what is running here, next to what is written down.
//!
//! The question this exists to answer was asked on 2026-08-11 and could
//! not be: a runner held port 22087, the rule said find its owner before
//! touching it, and the ledger the rule pointed at had no record of it.
//! It was on the books the whole time, in another workspace's books.
//!
//! Neither side alone answers it. The machine's ledgers say what somebody
//! *said* they opened; `lsof` says what is *actually* listening. This
//! prints both, and when only one has something the row says which.
//!
//! It never acts. No process is signalled and no ledger is written. It
//! exits 1 when a ledger could not be read (named in the output), since
//! a device left out of the list is one a reader would take as free.

use smix_capsule::runner_view::{self, Seen};
use smix_lease::store::{self, CheckoutLedgers, LeaseDir};

/// Read both sides and print them.
///
/// # Errors
///
/// Only a ledger that will not parse. A machine with no ledgers and
/// nothing listening is a normal answer, not a failure.
pub fn run(leases: &LeaseDir, prune: bool) -> Result<u8, crate::CliError> {
    let (machine, mut unreadable) = ledgers_in(leases.device_ids(), |id| store::read(leases, id));
    // The tree underfoot, read for one purpose: to say which checkout
    // has a record of a runner this machine's ledgers do not. It names
    // nothing else and decides nothing — the rule since the ledgers
    // moved is that a checkout's book may stop a decision, and here
    // there is no decision to stop.
    let checkout_dir = std::env::current_dir()
        .ok()
        .and_then(|cwd| CheckoutLedgers::discover(&cwd));
    let checkout: Vec<(String, smix_lease::Lease)> = match &checkout_dir {
        Some(c) => {
            let (read, bad) = ledgers_in(c.device_ids(), |id| c.read(id));
            unreadable.extend(bad.into_iter().map(|(id, why)| (format!("{c}: {id}"), why)));
            read
        }
        None => Vec::new(),
    };

    let listeners = runner_view::listeners();
    // The Android half of "is this row still alive". An iOS runner is
    // found by its listener; an Android one has none, and this command
    // used to answer `not-probed` about every Android row — so a reader
    // was sent to `ps` with a bare pid, which a consumer did four times
    // in one session and found four dead processes.
    //
    // the recorded start time is compared too, so a pid that now belongs
    // to something else reads as gone instead of as the runner; one the
    // process table could not answer for is neither
    let mut live_pids = std::collections::HashSet::new();
    let mut unverifiable = std::collections::HashMap::new();
    for proc in machine
        .iter()
        .flat_map(|(_, lease)| lease.known_resources())
        .filter_map(|r| match r {
            smix_lease::Resource::AndroidRunner { proc, .. } => Some(proc),
            _ => None,
        })
    {
        match smix_lease::holder::probe_checked(proc) {
            Ok(p) if p.pid_exists && p.identity_matches => {
                live_pids.insert(proc.pid);
            }
            Ok(_) => {}
            Err(e) => {
                unverifiable.insert(proc.pid, e.0);
            }
        }
    }
    let rows = runner_view::attribute(&machine, &listeners, &checkout, &live_pids);
    let mut pruned = 0usize;
    let mut failed_prunes = 0usize;

    if rows.is_empty() && unreadable.is_empty() {
        println!(
            "no runner ledgers under {leases}, and nothing on this machine is \
             listening as a smix runner"
        );
        return Ok(0);
    }

    for row in &rows {
        match &row.seen {
            Seen::Both {
                app_pid,
                ledger_session_pid,
                live_session_pid,
            } => {
                println!(
                    ":{:<6} {:<40} both          app pid {app_pid}, ledger session pid \
                     {ledger_session_pid}",
                    row.port, row.device_id
                );
                // Two pids for one runner is the healthy state — the
                // ledger records the `xcodebuild` on this host, the
                // socket belongs to the app inside the simulator. Only
                // say something when the live session is not the one
                // written down.
                match live_session_pid {
                    Some(live) if live != ledger_session_pid => println!(
                        "{:>8} the session driving it now is pid {live}, not the one \
                         recorded",
                        ""
                    ),
                    None => println!(
                        "{:>8} no xcodebuild session here answers for it — it keeps \
                         serving after the session that started it exits",
                        ""
                    ),
                    _ => {}
                }
            }
            Seen::LedgerOnly { ledger_pid } => {
                println!(
                    ":{:<6} {:<40} ledger-only   recorded at pid {ledger_pid}; nothing is \
                     listening there",
                    row.port, row.device_id
                );
            }
            Seen::ProcessGone { ledger_pid } if unverifiable.contains_key(ledger_pid) => {
                println!(
                    ":{:<6} {:<40} unverifiable ({})",
                    row.port, row.device_id, unverifiable[ledger_pid]
                );
            }
            Seen::ProcessGone { ledger_pid } => {
                println!(
                    ":{:<6} {:<40} process-gone  recorded at pid {ledger_pid}; that \
                     process is no longer running",
                    row.port, row.device_id
                );
                if prune {
                    // Only the runner row. A device may also carry a boot
                    // row or a claim, and those answer a different
                    // question — who may switch it off — which this
                    // command has said nothing about.
                    match smix_lease::store::drop_resource_kind(
                        leases,
                        &row.device_id,
                        &smix_lease::Resource::AndroidRunner {
                            port: row.port,
                            serial: row.device_id.clone(),
                            proc: smix_lease::store::identify_self(),
                            bundle: None,
                        },
                    ) {
                        Ok(()) => {
                            pruned += 1;
                            println!("{:>8} pruned.", "");
                        }
                        Err(e) => {
                            println!("{:>8} could not prune it: {e}", "");
                            failed_prunes += 1;
                        }
                    }
                } else {
                    println!(
                        "{:>8} nothing to stop. `smix runner list --prune` clears \
                         rows like this one.",
                        ""
                    );
                }
            }
            Seen::ProcessOnly {
                app_pid,
                session_pid,
                named_by,
            } => {
                println!(
                    ":{:<6} {:<40} process-only  app pid {app_pid}{}",
                    row.port,
                    row.device_id,
                    match session_pid {
                        Some(p) => format!(", session pid {p}"),
                        None => String::new(),
                    }
                );
                println!("{:>8} this machine's ledgers have no record of it.", "");
                if let (Some(c), Some(_)) = (&checkout_dir, named_by) {
                    println!(
                        "{:>8} {c} names this device — that book is evidence about \
                         where to look, not authority.",
                        ""
                    );
                }
            }
            Seen::NotProbed { ledger_pid, why } => {
                println!(
                    ":{:<6} {:<40} not-probed    recorded at pid {ledger_pid} — {why}",
                    row.port, row.device_id
                );
            }
        }
    }
    for (id, why) in &unreadable {
        println!("{id:<48} unreadable    {why}");
    }
    if prune {
        println!();
        if failed_prunes > 0 {
            // Kept visible rather than folded into the count: a row that
            // would not go is the one worth looking at.
            println!(
                "pruned {pruned} row(s); {failed_prunes} would not go — \
                 the ledger still holds them and the next run will say so again"
            );
            return Ok(1);
        }
        println!(
            "pruned {pruned} row(s) whose recorded process had ended. \
             Boot rows and claims are untouched: they answer who may switch a \
             device off, which this command has not looked at."
        );
    }
    Ok(u8::from(!unreadable.is_empty()))
}

/// Every ledger the listing names, paired with its device id, and the
/// ones that could not be read with the reason.
type Ledgers = Vec<(String, smix_lease::Lease)>;

fn ledgers_in(
    ids: Result<Vec<String>, store::LeaseError>,
    read: impl Fn(&str) -> Result<Option<smix_lease::Lease>, store::LeaseError>,
) -> (Ledgers, Vec<(String, String)>) {
    let ids = match ids {
        Ok(ids) => ids,
        Err(e) => {
            return (
                Vec::new(),
                vec![("(the ledger directory)".into(), e.to_string())],
            );
        }
    };
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for id in ids {
        match read(&id) {
            Ok(Some(lease)) => good.push((id, lease)),
            Ok(None) => {}
            Err(e) => bad.push((id, e.to_string())),
        }
    }
    (good, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_lease(id: &str) -> smix_lease::Lease {
        serde_json::from_value(serde_json::json!({
            "deviceId": id,
            "holder": {"pid": 1, "startedAt": "x", "cmd": "smix run"},
            "acquiredAt": "a", "heartbeatAt": "a", "resources": []
        }))
        .expect("a lease")
    }

    #[test]
    fn a_ledger_that_cannot_be_read_is_listed_as_unreadable() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(tmp.path());
        store::write(&leases, &a_lease("UDID-GOOD")).expect("write");
        std::fs::write(tmp.path().join("UDID-BAD.json"), "{not json").expect("write");
        let (read, bad) = ledgers_in(leases.device_ids(), |id| store::read(&leases, id));
        assert_eq!(read.len(), 1, "{read:?}");
        assert!(
            bad.iter()
                .any(|(id, why)| id == "UDID-BAD" && why.contains("malformed")),
            "expected UDID-BAD listed as unreadable, got {bad:?}"
        );
    }

    #[test]
    fn a_listing_that_failed_is_unreadable_not_empty() {
        let (read, bad) = ledgers_in(
            Err(store::LeaseError::Io {
                path: "/tmp/machine/leases".into(),
                source: std::io::Error::other("EIO"),
            }),
            |_| Ok(None),
        );
        assert!(read.is_empty());
        assert_eq!(
            bad.len(),
            1,
            "expected the failed listing said, got {bad:?}"
        );
    }

    #[test]
    fn readable_ledgers_are_all_read() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(tmp.path());
        store::write(&leases, &a_lease("UDID-A")).expect("write");
        store::write(&leases, &a_lease("UDID-B")).expect("write");
        let (read, bad) = ledgers_in(leases.device_ids(), |id| store::read(&leases, id));
        assert_eq!(read.len(), 2);
        assert!(bad.is_empty(), "{bad:?}");
    }
}

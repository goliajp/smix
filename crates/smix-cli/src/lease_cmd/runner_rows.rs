//! The Android runner rows of a ledger: which record a process that has
//! ended, and deleting exactly those.

use super::*;

/// One Android runner row of a ledger, and what was found of the process
/// it records.
pub(super) struct RunnerRow {
    port: u16,
    pid: u32,
    found: Found,
}

enum Found {
    Alive,
    /// The process ended, and the ledger's holder is alive: the ledger is
    /// its holder's to write.
    EndedButHeld,
    Ended,
    Unverifiable(String),
}

impl RunnerRow {
    pub(super) fn said(&self, holder_pid: u32) -> String {
        let row = format!(
            "runner row on :{} — recorded process pid {}",
            self.port, self.pid
        );
        match &self.found {
            Found::Alive => format!("{row} is running — kept"),
            Found::EndedButHeld => {
                format!("{row} has ended, and the ledger's holder pid {holder_pid} is alive — kept")
            }
            Found::Ended => format!("{row} has ended — removing"),
            Found::Unverifiable(why) => format!("{row} could not be checked ({why}) — kept"),
        }
    }
}

/// Each Android runner row of this ledger, judged on its own. An Android
/// runner has no listener to find, so the recorded pid and start time are
/// the evidence; one the process table could not answer for is kept.
pub(super) fn runner_rows(
    held: &smix_lease::Held,
    probe: impl Fn(
        &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable>,
) -> Vec<RunnerRow> {
    let holder_alive = held.holder.pid_exists && held.holder.identity_matches;
    held.lease
        .known_resources()
        .filter_map(|r| match r {
            smix_lease::Resource::AndroidRunner { port, proc, .. } => Some((*port, proc)),
            _ => None,
        })
        .map(|(port, proc)| RunnerRow {
            port,
            pid: proc.pid,
            found: match probe(proc) {
                Ok(p) if p.pid_exists && p.identity_matches => Found::Alive,
                Ok(_) if holder_alive => Found::EndedButHeld,
                Ok(_) => Found::Ended,
                Err(e) => Found::Unverifiable(e.0),
            },
        })
        .collect()
}

/// The port and recorded pid of each row judged ended.
pub(super) fn ended_of(rows: &[RunnerRow]) -> Vec<(u16, u32)> {
    rows.iter()
        .filter(|r| matches!(r.found, Found::Ended))
        .map(|r| (r.port, r.pid))
        .collect()
}

/// Delete the rows judged ended, and only those: the ledger is read again
/// and judged again first, so a holder that took it since, or a runner
/// row written since, is left as it is. Returns how many rows went.
pub(super) fn drop_ended(
    leases: &LeaseDir,
    id: &str,
    judged: &[(u16, u32)],
) -> Result<usize, crate::CliError> {
    let facts = store::collect_facts(leases, id).map_err(to_cli_error)?;
    let Some(held) = &facts.existing else {
        return Ok(0);
    };
    let still: Vec<(u16, u32)> = ended_of(&runner_rows(held, smix_lease::holder::probe_checked))
        .into_iter()
        .filter(|row| judged.contains(row))
        .collect();
    for (port, pid) in judged.iter().filter(|row| !still.contains(row)) {
        println!("  {id}: runner row on :{port} (pid {pid}) changed while this ran — kept");
    }
    if still.is_empty() {
        return Ok(0);
    }
    store::retain_resources(leases, id, |r| match r {
        smix_lease::Resource::AndroidRunner { port, proc, .. } => {
            !still.contains(&(*port, proc.pid))
        }
        _ => true,
    })
    .map_err(to_cli_error)?;
    Ok(still.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(holder_alive: bool) -> smix_lease::Held {
        let runner = |port: u16, pid: u32| {
            serde_json::json!({
                "kind": "androidRunner", "port": port, "serial": "emulator-5994",
                "proc": {"pid": pid, "startedAt": "x", "cmd": "smix runner up"}
            })
        };
        let lease: smix_lease::Lease = serde_json::from_value(serde_json::json!({
            "deviceId": "emulator-5994",
            "holder": {"pid": 7, "startedAt": "x", "cmd": "smix run"},
            "acquiredAt": "a", "heartbeatAt": "b",
            "resources": [
                {"kind": "booted", "byUs": true},
                runner(28094, 11), runner(28095, 12), runner(28096, 13)
            ]
        }))
        .expect("a lease");
        smix_lease::Held {
            lease,
            holder: smix_lease::HolderProbe {
                pid_exists: holder_alive,
                identity_matches: holder_alive,
            },
            any_resource_alive: true,
        }
    }

    fn probe(
        proc: &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable> {
        match proc.pid {
            11 => Ok(smix_lease::HolderProbe {
                pid_exists: false,
                identity_matches: false,
            }),
            12 => Ok(smix_lease::HolderProbe {
                pid_exists: true,
                identity_matches: true,
            }),
            _ => Err(smix_lease::procinfo::ProcUnreadable("ps: EIO".into())),
        }
    }

    #[test]
    fn each_runner_row_is_judged_on_its_own() {
        let rows = runner_rows(&held(false), probe);
        assert_eq!(rows.len(), 3);
        assert_eq!(ended_of(&rows), [(28094, 11)]);
        assert!(rows[0].said(7).ends_with("has ended — removing"));
        assert!(rows[1].said(7).ends_with("is running — kept"));
        assert!(
            rows[2]
                .said(7)
                .ends_with("could not be checked (ps: EIO) — kept"),
            "{}",
            rows[2].said(7)
        );
        // a ledger somebody holds is its holder's to write
        let rows = runner_rows(&held(true), probe);
        assert_eq!(ended_of(&rows), []);
        assert!(rows[0].said(7).ends_with("holder pid 7 is alive — kept"));
    }
}

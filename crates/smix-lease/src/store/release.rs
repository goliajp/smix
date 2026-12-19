//! What a device that is given back keeps in its ledger.

use super::*;
use crate::procinfo::ProcUnreadable;
use std::mem::discriminant;

/// Drop the process rows this holder opened, keeping the ones it
/// inherited whose process is still there.
///
/// [`drop_process_rows`] predates adoption, when a freshly acquired
/// lease was always empty and every process row was therefore the
/// holder's own. An adopter's lease starts with the previous session's
/// services in it — a runner, its forwarder — and dropping those rows on
/// release erased the ledger's memory of processes that were still
/// running. The forwarder that nothing could find again was exactly
/// this: alive, serving, and written down nowhere.
///
/// A service inherited and since replaced by another of its kind is kept as
/// the one now recorded; any other kind only as the very row in `keep`.
///
/// Of those, a row whose process was read and found gone goes: left there,
/// the next command would take the device for an abandoned session and shut
/// down a simulator smix booted. Two stay all the same. A runner and its
/// supervisor stay while either runs: the supervisor restarts the runner from
/// its row, `runner down` finds the supervisor through that one, and
/// `runner cycle` starts a supervisor again when one is recorded. An Android
/// runner stays, because the server on the device outlives the process
/// recorded here.
pub fn drop_process_rows_except(
    dir: &LeaseDir,
    device_id: &str,
    keep: &[Resource],
) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    let inherited = |r: &Resource| {
        // a supervisor that restarts its runner under this lease writes new rows
        let replaced = |k| crate::is_service(r) && discriminant(k) == discriminant(r);
        keep.iter().any(|k| k == r || replaced(k))
    };
    let either_runs = lease
        .known_resources()
        .any(|r| paired(r) && inherited(r) && !left_nothing(r));
    lease.resources.retain(|row| {
        row.known().is_none_or(|r| {
            let stays = (either_runs && paired(r)) || !left_nothing(r);
            !crate::is_process_backed(r) || (inherited(r) && stays)
        })
    });
    write_or_remove(dir, device_id, &lease)
}

/// Is the process of this row gone, and nothing of it left to close?
fn left_nothing(r: &Resource) -> bool {
    match r {
        Resource::Runner { proc, .. }
        | Resource::Recording { proc, .. }
        | Resource::Supervisor { proc }
        | Resource::PortForward { proc, .. } => is_gone(proc, &crate::holder::probe_checked(proc)),
        // its close ends the server on the device, process or none
        Resource::AndroidRunner { .. }
        | Resource::ReversePort { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::Emulator { .. }
        | Resource::Environment { .. } => false,
    }
}

/// Read, and not there any more. A process that could not be read is not
/// gone, and neither is a live pid whose row has no start time to compare.
fn is_gone(recorded: &ProcIdentity, probe: &Result<HolderProbe, ProcUnreadable>) -> bool {
    probe
        .as_ref()
        .is_ok_and(|p| !p.pid_exists || (!p.identity_matches && !recorded.started_at.is_empty()))
}

/// Is this an iOS runner or its supervisor, which are kept together?
fn paired(r: &Resource) -> bool {
    match r {
        Resource::Runner { .. } | Resource::Supervisor { .. } => true,
        Resource::Recording { .. }
        | Resource::PortForward { .. }
        | Resource::AndroidRunner { .. }
        | Resource::ReversePort { .. }
        | Resource::Booted { .. }
        | Resource::Claimed { .. }
        | Resource::Emulator { .. }
        | Resource::Environment { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // red when a process the table could not answer for is taken for a gone one
    #[test]
    fn only_a_process_that_was_read_can_be_gone() {
        let started = |at: &str| ProcIdentity {
            pid: 4242,
            started_at: at.into(),
            cmd: "stand-in".into(),
        };
        let saw = |pid_exists, identity_matches| {
            Ok(HolderProbe {
                pid_exists,
                identity_matches,
            })
        };
        let dated = started("Thu Sep 24 10:00:00 2026");
        let undated = started("");
        let cases = [
            (&dated, saw(false, false), true),
            (&dated, saw(true, false), true),
            (&dated, saw(true, true), false),
            (&dated, Err(ProcUnreadable("not answered".into())), false),
            (&undated, saw(false, false), true),
            (&undated, saw(true, false), false),
        ];
        for (recorded, probe, gone) in &cases {
            assert_eq!(is_gone(recorded, probe), *gone, "{recorded:?} {probe:?}");
        }
    }
}

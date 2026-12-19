use super::*;
use std::mem::discriminant;

/// Record a resource against a device, creating the ledger if this is
/// the first thing opened on it.
///
/// A resource of the same kind replaces the one already recorded rather
/// than stacking beside it. A device has one runner, one recording, and
/// one boot state; a second row for any of them would be a second thing
/// to tear down that never existed.
pub fn add_resource(dir: &LeaseDir, device_id: &str, resource: Resource) -> Result<(), LeaseError> {
    let now = now_rfc3339();
    let mut lease = read(dir, device_id)?.unwrap_or_else(|| Lease {
        device_id: device_id.to_string(),
        holder: identify_self(),
        acquired_at: now.clone(),
        heartbeat_at: now.clone(),
        resources: Vec::new(),
    });
    // Starting something under a holder that holds nothing makes this
    // process the holder: the other is not this resource's owner.
    if crate::is_process_backed(&resource) && !crate::holds_something(&lease) {
        lease.holder = identify_self();
    }
    let same_kind = std::mem::discriminant(&resource);
    // A row this binary cannot read is never what is being replaced, so
    // it survives the de-duplication. Every `retain` in this file
    // defaults the unnamed row to kept for the same reason: dropping
    // what you could not read is the one outcome worse than refusing to
    // read it.
    lease.resources.retain(|row| {
        row.known()
            .is_none_or(|r| std::mem::discriminant(r) != same_kind)
    });
    let owned = crate::owners::current().filter(|_| crate::owners::takes_an_owner(&resource));
    let kind = crate::owners::kind_of(&resource);
    lease.resources.push(Row::Known(resource));
    lease.heartbeat_at = now.clone();
    write(dir, &lease)?;
    match owned {
        Some(owner) => crate::owners::note(dir, device_id, &kind, &owner, &now),
        None => Ok(()),
    }
}

/// Write down that this device was booted, without losing an earlier
/// answer to the same question.
///
/// `by_us` is about one transition, off to on, so `true` is sticky: a later
/// call finding the device already up learns nothing about it, and only a
/// shutdown (which drops the row) ends it. A boot this call performed over
/// a ledger nobody holds starts a new lease, because that ledger is the
/// device's previous life; writing into it handed the new life a dead
/// holder and an old `acquired_at`, and its departure was then never kept
/// (2026-09-25). A ledger a live process holds is written into as before.
pub fn record_boot(dir: &LeaseDir, device_id: &str, by_us: bool) -> Result<(), LeaseError> {
    // A live holder — this process among them — keeps its ledger.
    if by_us && let Some(previous) = read(dir, device_id)? {
        let held = checked_probe(&previous.holder)?;
        if !(held.pid_exists && held.identity_matches) {
            remove(dir, device_id)?;
        }
    }
    let already = read(dir, device_id)?.is_some_and(|l| {
        l.known_resources()
            .any(|r| matches!(r, Resource::Booted { by_us: true }))
    });
    add_resource(
        dir,
        device_id,
        Resource::Booted {
            by_us: by_us || already,
        },
    )
}

/// Record a route the device dials, keyed by the port it dials.
///
/// [`add_resource`] replaces a row of the same kind, which is right for
/// the one-per-device resources it was written for and wrong here: a
/// device can dial several host services at once, and a second route
/// must not evict the first. Re-opening the same device port restates
/// it, because that is what adb does with it.
pub fn record_reverse(
    dir: &LeaseDir,
    device_id: &str,
    serial: &str,
    device_port: u16,
    host_port: u16,
) -> Result<(), LeaseError> {
    let now = now_rfc3339();
    let mut lease = read(dir, device_id)?.unwrap_or_else(|| Lease {
        device_id: device_id.to_string(),
        holder: identify_self(),
        acquired_at: now.clone(),
        heartbeat_at: now.clone(),
        resources: Vec::new(),
    });
    lease.resources.retain(|row| !names_route(row, device_port));
    lease.resources.push(Row::Known(Resource::ReversePort {
        device_port,
        host_port,
        serial: serial.to_string(),
    }));
    lease.heartbeat_at = now;
    write(dir, &lease)
}

/// Forget one route, named by the port the device dials.
///
/// Same ending as [`drop_resource_kind`]: a ledger left holding nothing
/// worth tearing down is removed rather than kept as a husk that reads
/// like an occupied device.
pub fn drop_reverse(dir: &LeaseDir, device_id: &str, device_port: u16) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease.resources.retain(|row| !names_route(row, device_port));
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }
}

/// Is this row the route the device dials on `device_port`?
///
/// A row nobody can read is never it — the same default every `retain`
/// in this file takes, for the same reason: dropping what you could not
/// read is worse than refusing to read it.
fn names_route(row: &Row, device_port: u16) -> bool {
    matches!(
        row.known(),
        Some(Resource::ReversePort { device_port: p, .. }) if *p == device_port
    )
}

/// Write down that this holder answers for a device it did not boot, and
/// why. The row `record_boot` cannot write (`by_us: true` would hand a
/// teardown somebody else's device). Claiming twice restates, not adds.
pub fn record_claim(dir: &LeaseDir, device_id: &str, reason: &str) -> Result<(), LeaseError> {
    add_resource(
        dir,
        device_id,
        Resource::Claimed {
            at: now_rfc3339(),
            reason: Some(reason.to_string()),
        },
    )
}

/// Whether a ledger still says anything a later command must reason about.
///
/// Two kinds of row say nothing on their own: a boot row for a device
/// this holder found already up (it is not ours to shut down, so there
/// is nothing to tear down), and the row naming which AVD an emulator
/// is (it describes the device; it holds nothing). A ledger left with
/// only those is a husk that reads like an occupied device — and, for the
/// identity row, one that would later be read as a device that vanished,
/// when all that happened is that smix shut it down itself.
fn worth_keeping(lease: &Lease) -> bool {
    lease.resources.iter().any(|row| {
        row.known().is_none_or(|r| match r {
            // Rows that say something about a device without holding
            // anything that must be cleaned up. A new kind of row has to
            // be put on one side of this line by whoever adds it.
            Resource::Booted { by_us: false } | Resource::Emulator { .. } => false,
            Resource::Booted { by_us: true }
            // what it records is still to be put back
            | Resource::Environment { .. }
            | Resource::Runner { .. }
            | Resource::Recording { .. }
            | Resource::Supervisor { .. }
            | Resource::AndroidRunner { .. }
            | Resource::PortForward { .. }
            | Resource::ReversePort { .. }
            | Resource::Claimed { .. } => true,
        })
    })
}

/// Forget every resource of one kind, and the ledger itself once nothing
/// worth tearing down is left.
pub fn drop_resource_kind(
    dir: &LeaseDir,
    device_id: &str,
    sample: &Resource,
) -> Result<(), LeaseError> {
    let kind = std::mem::discriminant(sample);
    retain_resources(dir, device_id, |r| std::mem::discriminant(r) != kind)
}

/// Keep the rows `keep` says to and the rows of a kind this build does not
/// know, and forget the ledger itself once nothing worth tearing down is
/// left. The ledger is read here, so `keep` judges what it holds now.
pub fn retain_resources(
    dir: &LeaseDir,
    device_id: &str,
    keep: impl Fn(&Resource) -> bool,
) -> Result<(), LeaseError> {
    retain_resources_if(dir, device_id, |_| true, keep).map(|_| ())
}

/// Apply [`retain_resources`] only if the lease read for editing still
/// passes `matches`. Returns false when the lease is absent or changed.
pub fn retain_resources_if(
    dir: &LeaseDir,
    device_id: &str,
    matches: impl FnOnce(&Lease) -> bool,
    keep: impl Fn(&Resource) -> bool,
) -> Result<bool, LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(false);
    };
    if !matches(&lease) {
        return Ok(false);
    }
    lease.resources.retain(|row| row.known().is_none_or(&keep));
    if worth_keeping(&lease) {
        write(dir, &lease)
    } else {
        remove(dir, device_id)
    }?;
    Ok(true)
}

/// Forget every process-backed row, keeping the device's boot state.
///
/// What a lease covers is the things a holder started; whether smix
/// turned the device on is a separate fact with a longer life. Dropping
/// the boot row here would lose the right to shut down a device smix
/// booted, which is the one thing that stops teardown from turning off
/// somebody else's device — and from leaving its own running.
pub fn drop_process_rows(dir: &LeaseDir, device_id: &str) -> Result<(), LeaseError> {
    retain_resources(dir, device_id, |r| !crate::is_process_backed(r))
}

/// Drop the process rows this holder opened, keeping the ones it
/// inherited.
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
pub fn drop_process_rows_except(
    dir: &LeaseDir,
    device_id: &str,
    keep: &[Resource],
) -> Result<(), LeaseError> {
    retain_resources(dir, device_id, |r| {
        // a supervisor that restarts its runner under this lease writes new rows
        let replaced = |k| crate::is_service(r) && discriminant(k) == discriminant(r);
        !crate::is_process_backed(r) || keep.iter().any(|k| k == r || replaced(k))
    })
}

/// Point the ledger's holder at a different process.
///
/// `smix record start` needs this: the recording outlives the command
/// that started it, so leaving that command as the holder would have the
/// very next smix command find a dead holder with a live recording — read
/// it as an orphan, and stop the recording somebody deliberately started.
/// Handing the holder role to the recording process itself makes the
/// ledger say what is true: this device is busy for as long as that
/// process runs.
pub fn set_holder(dir: &LeaseDir, device_id: &str, holder: ProcIdentity) -> Result<(), LeaseError> {
    let Some(mut lease) = read(dir, device_id)? else {
        return Ok(());
    };
    lease.holder = holder;
    lease.heartbeat_at = now_rfc3339();
    write(dir, &lease)
}

/// Gather everything `assess` needs.
pub fn collect_facts(dir: &LeaseDir, device_id: &str) -> Result<Facts, LeaseError> {
    let existing = match read(dir, device_id)? {
        Some(lease) => Some(held(lease)?),
        None => None,
    };
    Ok(Facts {
        existing,
        now: now_rfc3339(),
        self_pid: std::process::id(),
    })
}

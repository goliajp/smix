use smix_lease::{
    Lease, Resource,
    store::{self, LeaseDir},
};

/// Stop the port forwarder the device's ledger records, and drop its row
/// once it is confirmed stopped.
///
/// The forwarder is its own process on purpose — `up` exits and the pipe
/// must not — which means nothing dies with the runner: the one that
/// outlived a passing e2e by five hours was still forwarding to a phone
/// whose runner was long gone. A ledger that cannot be read, or a
/// forwarder that did not stop, is an `Err` and its row stays, so the
/// next `down` or reconcile finds it.
pub fn stop_forwards(leases: &LeaseDir, udid: &str) -> Result<Vec<String>, String> {
    stop_forwards_guarded(leases, udid, |port| {
        crate::holder_gate::ios_forward_holder(leases, port, udid, false)
            .map(|()| true)
            .map_err(String::from)
    })
}

fn stop_forwards_guarded(
    leases: &LeaseDir,
    udid: &str,
    authorize: impl Fn(u16) -> Result<bool, String>,
) -> Result<Vec<String>, String> {
    let Some(lease) = store::read(leases, udid)
        .map_err(|e| format!("the port forward on {udid} was left alone: {e}"))?
    else {
        return Ok(Vec::new());
    };
    stop_forward_rows(leases, udid, &lease, lease.known_resources(), authorize)
}

pub(crate) fn stop_forward_rows<'a>(
    leases: &LeaseDir,
    udid: &str,
    lease: &Lease,
    rows: impl IntoIterator<Item = &'a Resource>,
    authorize: impl Fn(u16) -> Result<bool, String>,
) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    let mut left = Vec::new();
    for row in rows {
        if let Resource::PortForward {
            local_port, proc, ..
        } = row
        {
            let can_act =
                || Ok(authorize(*local_port)? && still_recorded(leases, udid, lease, row)?);
            match stop_forward(*local_port, proc, can_act) {
                Ok(Some(lines)) => {
                    if let Err(why) = forget_forward(leases, udid, lease, row, can_act) {
                        left.push(why);
                    }
                    said.extend(lines);
                }
                Ok(None) => {}
                Err(why) => left.push(why),
            }
        }
    }
    if left.is_empty() {
        Ok(said)
    } else {
        Err(format!(
            "{}; unsettled ledger rows are kept for the next `runner down`",
            left.join("; ")
        ))
    }
}

fn still_recorded(
    leases: &LeaseDir,
    udid: &str,
    expected: &Lease,
    row: &Resource,
) -> Result<bool, String> {
    let Some(current) = store::read(leases, udid)
        .map_err(|e| format!("the port forward on {udid} was left alone: {e}"))?
    else {
        return Ok(false);
    };
    if !current.device_id.eq_ignore_ascii_case(udid) || !super::same_lease(expected, &current) {
        return Err(format!(
            "the port forward on {udid} was left alone: its ledger holder changed"
        ));
    }
    Ok(current.known_resources().any(|current| current == row))
}

fn stop_forward(
    port: u16,
    proc: &smix_lease::ProcIdentity,
    authorize: impl FnOnce() -> Result<bool, String>,
) -> Result<Option<[String; 2]>, String> {
    if !authorize()? {
        return Ok(None);
    }
    let outcome = crate::reconcile::stop_port_forward(port, proc);
    if !outcome.is_clean() {
        return Err(outcome.line());
    }
    Ok(Some([
        format!("stopping port forward on {port}: pid={}", proc.pid),
        format!("  {}", outcome.line()),
    ]))
}

fn forget_forward(
    leases: &LeaseDir,
    udid: &str,
    lease: &Lease,
    row: &Resource,
    authorize: impl FnOnce() -> Result<bool, String>,
) -> Result<(), String> {
    if authorize()? {
        store::retain_resources_if(
            leases,
            udid,
            |current| super::same_lease(lease, current),
            |current| current != row,
        )
        .map_err(|e| {
            format!("the port forward on {udid} stopped, but its ledger row was not dropped: {e}")
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::ProcIdentity;

    #[test]
    fn a_new_forward_row_is_kept_after_the_old_process_exits() {
        let root = tempfile::tempdir().expect("disposable ledger directory");
        let leases = LeaseDir::at(root.path().join("leases"));
        let udid = "FORWARD-ROW-SWAP";
        let row = |command: &str| Resource::PortForward {
            local_port: 11115,
            device_port: 11115,
            proc: ProcIdentity {
                pid: 0,
                started_at: String::new(),
                cmd: command.into(),
            },
        };
        store::add_resource(&leases, udid, row("departed forward"))
            .expect("write the original forward");
        let checks = std::cell::Cell::new(0);
        let replacement = row("replacement forward");
        let result = stop_forwards_guarded(&leases, udid, |_| {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                store::add_resource(&leases, udid, replacement.clone())
                    .expect("another run recorded a new forward before the old row was removed");
            }
            Ok(true)
        })
        .expect("the original process is already gone");
        assert_eq!(
            checks.get(),
            2,
            "checked before stopping and editing the ledger"
        );
        assert_eq!(result.len(), 2, "{result:?}");
        let current = store::read(&leases, udid)
            .expect("read")
            .expect("ledger remains");
        assert_eq!(
            current.known_resources().collect::<Vec<_>>(),
            [&replacement]
        );
    }
}

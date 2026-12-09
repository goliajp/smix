//! `record start` and `record stop` read the device's ledger again
//! after they wrote it.

use super::{Recording, recording_of};
use crate::cmd::host_read_back::{Object, device, print};
use crate::outcome::{Verified, changes, fields};
use smix_lease::store;

/// What the ledger, read again, says of a recording that was started
/// into `output`, or with `None` of one that was stopped.
fn recorded(
    lease: Result<Option<smix_lease::Lease>, String>,
    output: Option<&str>,
) -> (Option<Object>, Verified) {
    let lease = match lease {
        Ok(lease) => lease,
        Err(e) => {
            return (
                None,
                Verified::No(format!("the ledger could not be read afterwards: {e}")),
            );
        }
    };
    let found = recording_of(lease.as_ref());
    let after = match &found {
        Recording::None => fields!({ "recording": false }),
        Recording::Live { path, pid }
        | Recording::LeftBehind { path, pid }
        | Recording::Unverifiable { path, pid, .. } => {
            fields!({ "recording": matches!(found, Recording::Live { .. }), "output": path, "pid": pid })
        }
    };
    let verified = match (output, &found) {
        (None, Recording::None) => Verified::Yes,
        (None, _) => Verified::No("the ledger still holds a recording row".into()),
        (Some(asked), Recording::Live { path, .. }) if *path == asked => Verified::Yes,
        (Some(_), Recording::Live { path, .. }) => Verified::No(format!(
            "the ledger's recording writes to {path}, not the file asked for"
        )),
        (Some(_), Recording::None) => Verified::No("the ledger holds no recording row".into()),
        (Some(_), Recording::LeftBehind { pid, .. }) => Verified::No(format!(
            "the recorder the ledger names (pid {pid}) is not running"
        )),
        (Some(_), Recording::Unverifiable { pid, why, .. }) => Verified::No(format!(
            "whether the recorder (pid {pid}) is running could not be read: {why}"
        )),
    };
    (Some(after), verified)
}

/// `record stop` left `udid` not recording.
pub(super) fn stopped(leases: &store::LeaseDir, udid: &str) {
    let lease = store::read(leases, udid).map_err(|e| e.to_string());
    let (after, verified) = recorded(lease, None);
    print(changes::RECORD_STOP.done(device(udid), verified), after);
}

/// `record start` left `udid` recording into `output`.
pub(super) fn started(leases: &store::LeaseDir, udid: &str, output: &std::path::Path) {
    let lease = store::read(leases, udid).map_err(|e| e.to_string());
    let (after, verified) = recorded(lease, Some(&output.display().to_string()));
    print(changes::RECORD_START.done(device(udid), verified), after);
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::{Lease, ProcIdentity, Resource};

    fn lease_recording(path: &str, proc: ProcIdentity) -> Result<Option<Lease>, String> {
        Ok(Some(Lease {
            device_id: "UDID-1".into(),
            holder: store::identify_self(),
            acquired_at: "2026-08-06T10:00:00Z".into(),
            heartbeat_at: "2026-08-06T10:00:00Z".into(),
            resources: vec![smix_lease::Row::Known(Resource::Recording {
                path: path.into(),
                proc,
            })],
        }))
    }

    fn ended() -> ProcIdentity {
        ProcIdentity {
            pid: 0,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "simctl io recordVideo".into(),
        }
    }

    fn why(verified: &Verified) -> &str {
        match verified {
            Verified::No(why) => why,
            Verified::Yes => panic!("verified"),
        }
    }

    #[test]
    fn a_start_is_verified_by_a_live_recorder_writing_the_file_asked_for() {
        let live = || lease_recording("/tmp/run.mov", store::identify_self());
        let (after, verified) = recorded(live(), Some("/tmp/run.mov"));
        assert_eq!(verified, Verified::Yes);
        let after = serde_json::Value::Object(after.expect("read"));
        assert_eq!(after["recording"], true);
        assert_eq!(after["output"], "/tmp/run.mov");

        assert!(why(&recorded(live(), Some("/tmp/other.mov")).1).contains("/tmp/run.mov"));
        assert!(why(&recorded(Ok(None), Some("/tmp/run.mov")).1).contains("no recording row"));
        let left = recorded(
            lease_recording("/tmp/run.mov", ended()),
            Some("/tmp/run.mov"),
        );
        assert!(why(&left.1).contains("is not running"));
    }

    #[test]
    fn a_stop_is_verified_by_a_ledger_without_a_recording_row() {
        let (after, verified) = recorded(Ok(None), None);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(after, Some(fields!({ "recording": false })));
        let still = recorded(lease_recording("/tmp/run.mov", ended()), None);
        assert!(why(&still.1).contains("still holds a recording row"));
        let (after, verified) = recorded(Err("not JSON".into()), None);
        assert!(after.is_none());
        assert!(why(&verified).contains("not JSON"));
    }
}

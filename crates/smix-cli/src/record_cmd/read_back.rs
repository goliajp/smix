//! `record start` and `record stop` read the device's ledger again
//! after they wrote it, and `stop` asks the process table for the
//! recorder it stopped.

use super::{Recording, recording_of};
use crate::cmd::host_read_back::{Object, device};
use crate::outcome::{Verified, changes, fields};
use smix_error::Cause;
use smix_lease::store;
use smix_runner_wire::ReadValue;

/// The recorder a stop was sent to: its pid, and whether the process
/// table still has it afterwards.
type Stopped = (u32, Result<bool, String>);

/// What the ledger, read again, says of a recording that was started
/// into `output`, or with `None` of one that was stopped; `stopped` is
/// the recorder a stop ended, when the ledger named one.
fn recorded(
    lease: Result<Option<smix_lease::Lease>, String>,
    output: Option<&str>,
    stopped: Option<Stopped>,
) -> (Option<Object>, Verified) {
    let lease = match lease {
        Ok(lease) => lease,
        Err(e) => {
            return (
                None,
                Verified::unread(format!("the ledger could not be read afterwards: {e}")),
            );
        }
    };
    let found = recording_of(lease.as_ref());
    let mut after = match &found {
        Recording::None => fields!({ "recording": false }),
        Recording::Live { path, pid }
        | Recording::LeftBehind { path, pid }
        | Recording::Unverifiable { path, pid, .. } => {
            fields!({ "recording": matches!(found, Recording::Live { .. }), "output": path, "pid": pid })
        }
    };
    if let Some((pid, running)) = &stopped {
        after.insert("pid".into(), (*pid).into());
        after.insert("running".into(), running.as_ref().ok().copied().into());
    }
    let verified = match (output, &found) {
        (None, Recording::None) => match stopped {
            None | Some((_, Ok(false))) => Verified::read_as_asked(&found),
            Some((pid, Ok(true))) => Verified::differs(
                Cause::Host,
                ReadValue::of(true.into()),
                format!("the recorder (pid {pid}) is still running after it was stopped"),
            ),
            Some((pid, Err(why))) => Verified::unread(format!(
                "whether the recorder (pid {pid}) still runs could not be read: {why}"
            )),
        },
        (
            None,
            Recording::Live { .. } | Recording::LeftBehind { .. } | Recording::Unverifiable { .. },
        ) => Verified::differs(
            Cause::Smix,
            ReadValue::flag(true),
            "the ledger still holds a recording row",
        ),
        (Some(asked), Recording::Live { path, .. }) if *path == asked => {
            Verified::read_as_asked(path)
        }
        (Some(_), Recording::Live { path, .. }) => Verified::differs(
            Cause::Smix,
            ReadValue::of((*path).into()),
            format!("the ledger's recording writes to {path}, not the file asked for"),
        ),
        (Some(_), Recording::None) => Verified::differs(
            Cause::Smix,
            ReadValue::flag(false),
            "the ledger holds no recording row",
        ),
        (Some(_), Recording::LeftBehind { pid, .. }) => Verified::differs(
            Cause::Host,
            ReadValue::of(false.into()),
            format!("the recorder the ledger names (pid {pid}) is not running"),
        ),
        (Some(_), Recording::Unverifiable { pid, why, .. }) => Verified::unread(format!(
            "whether the recorder (pid {pid}) is running could not be read: {why}"
        )),
    };
    (Some(after), verified)
}

/// `record stop` left `udid` not recording. `recorder` is the process
/// the ledger named before the stop, when it named one.
pub(super) fn stopped(
    leases: &store::LeaseDir,
    udid: &str,
    recorder: Option<&smix_lease::ProcIdentity>,
) {
    let lease = store::read(leases, udid).map_err(|e| e.to_string());
    let stopped = recorder.map(|proc| {
        let running = smix_lease::holder::probe_checked(proc)
            .map(|found| found.pid_exists && found.identity_matches)
            .map_err(|e| e.to_string());
        (proc.pid, running)
    });
    let (after, verified) = recorded(lease, None, stopped);
    changes::RECORD_STOP
        .done(device(udid), verified)
        .after_read(after.as_ref())
        .print();
}

/// `record start` left `udid` recording into `output`.
pub(super) fn started(leases: &store::LeaseDir, udid: &str, output: &std::path::Path) {
    let lease = store::read(leases, udid).map_err(|e| e.to_string());
    let (after, verified) = recorded(lease, Some(&output.display().to_string()), None);
    changes::RECORD_START
        .done(device(udid), verified)
        .after_read(after.as_ref())
        .print();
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
        verified.why().expect("verified")
    }

    #[test]
    fn a_start_is_verified_by_a_live_recorder_writing_the_file_asked_for() {
        let live = || lease_recording("/tmp/run.mov", store::identify_self());
        let (after, verified) = recorded(live(), Some("/tmp/run.mov"), None);
        assert_eq!(verified, Verified::read_in_a_test());
        let after = serde_json::Value::Object(after.expect("read"));
        assert_eq!(after["recording"], true);
        assert_eq!(after["output"], "/tmp/run.mov");

        assert!(why(&recorded(live(), Some("/tmp/other.mov"), None).1).contains("/tmp/run.mov"));
        assert!(
            why(&recorded(Ok(None), Some("/tmp/run.mov"), None).1).contains("no recording row")
        );
        let left = recorded(
            lease_recording("/tmp/run.mov", ended()),
            Some("/tmp/run.mov"),
            None,
        );
        assert!(why(&left.1).contains("is not running"));
    }

    #[test]
    fn a_stop_is_verified_by_a_ledger_without_a_recording_row() {
        let (after, verified) = recorded(Ok(None), None, None);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after, Some(fields!({ "recording": false })));
        let still = recorded(lease_recording("/tmp/run.mov", ended()), None, None);
        assert!(why(&still.1).contains("still holds a recording row"));
        let live = recorded(
            lease_recording("/tmp/run.mov", store::identify_self()),
            None,
            None,
        );
        assert!(why(&live.1).contains("still holds a recording row"));
        let (after, verified) = recorded(Err("not JSON".into()), None, None);
        assert!(after.is_none());
        assert!(why(&verified).contains("not JSON"));
    }

    #[test]
    fn a_stop_is_not_verified_while_the_recorder_it_stopped_still_runs() {
        let (after, verified) = recorded(Ok(None), None, Some((4242, Ok(false))));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            after,
            Some(fields!({ "recording": false, "pid": 4242, "running": false }))
        );

        let (after, verified) = recorded(Ok(None), None, Some((4242, Ok(true))));
        assert_eq!(
            why(&verified),
            "the recorder (pid 4242) is still running after it was stopped"
        );
        assert_eq!(
            after,
            Some(fields!({ "recording": false, "pid": 4242, "running": true }))
        );

        let unread = Some((4242, Err("ps did not start".to_string())));
        let (after, verified) = recorded(Ok(None), None, unread);
        assert!(why(&verified).contains("could not be read: ps did not start"));
        assert_eq!(
            after,
            Some(fields!({ "recording": false, "pid": 4242, "running": null }))
        );
    }

    #[test]
    fn a_recorder_still_running_after_the_stop_fails_it() {
        let (_, verified) = recorded(Ok(None), None, Some((4242, Ok(true))));
        crate::outcome::held::result_fails_on_what_it_read(
            changes::RECORD_STOP.done(None, verified),
            "record stop",
        );
    }
}

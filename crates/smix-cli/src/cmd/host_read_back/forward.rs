//! The port forward a phone's runner is reached through, as `runner down`
//! reads it before and after the stop.

use super::{Object, Runner, device};
use crate::outcome::{Verified, changes, fields};
use smix_capsule::runner_rows::{forwards_on, recorded_forward};
use smix_error::Cause;
use smix_runner_wire::ReadValue;

/// The port forward recorded for `id`, or with no device the one on
/// `port`: its device and the pid its row names.
fn recorded(id: Option<&str>, port: u16) -> Result<Option<(String, u32)>, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    Ok(match id {
        Some(id) => recorded_forward(&leases, id)?.map(|(_, proc)| (id.to_string(), proc.pid)),
        None => forwards_on(&leases, port)?
            .into_iter()
            .next()
            .map(|(id, proc)| (id, proc.pid)),
    })
}

/// The forward `runner down` is about to stop with the runner on `port`,
/// or alone when a bring-up that failed left no runner there.
pub(crate) struct Forward {
    id: Option<String>,
    port: u16,
    was: Result<Option<(String, u32)>, String>,
}

impl Forward {
    /// Read before the stop, since the stop deletes the row that says it.
    pub(crate) fn before(id: Option<&str>, port: u16) -> Self {
        Self {
            id: id.map(str::to_string),
            port,
            was: recorded(id, port),
        }
    }

    /// `runner down` stopped an iOS runner, its forward, or a forward
    /// recorded with no runner.
    pub(crate) fn stopped(self, runner: Runner) {
        self.read_after(runner).print();
    }

    /// `runner down` attempted the stop and reported `why` it did not
    /// finish: the result carries what was read afterwards, and the
    /// command fails with the same sentence.
    pub(crate) fn not_stopped(self, runner: Runner, why: String) -> crate::CliError {
        // every part of an unfinished stop is this machine's: a process
        // not ended, a forward still recorded, a ledger row not dropped,
        // a port still answering
        self.read_after(runner)
            .failed(Cause::Host, why.clone())
            .noted()
            .print();
        crate::CliError::host(why)
    }

    fn read_after(self, runner: Runner) -> crate::outcome::Outcome {
        let now = recorded(self.id.as_deref(), self.port).map(|now| now.map(|(_, pid)| pid));
        let (after, verified) = gone(runner.host_side(), self.port, now);
        let was = self.was.as_ref().ok().and_then(|was| was.as_ref());
        let on = runner.id.as_deref().or(was.map(|(id, _)| id.as_str()));
        let result = changes::RUNNER_DOWN.done(on.and_then(device), verified);
        let result = match &self.was {
            Ok(was) => result.before(&fields!({ "forward": was.as_ref().map(|(_, pid)| *pid) })),
            Err(_) => result,
        };
        result.after_read(after.as_ref())
    }
}

/// What the host read of the runner after the stop, with the forward the
/// ledger records now beside it: one still there is a stop not verified.
fn gone(
    host_side: (Option<Object>, Verified),
    port: u16,
    now: Result<Option<u32>, String>,
) -> (Option<Object>, Verified) {
    let (Some(mut after), verified) = host_side else {
        return host_side;
    };
    after.insert(
        "forward".into(),
        now.as_ref().ok().copied().flatten().into(),
    );
    let verified = match (verified.split(), now) {
        (Err(kept), _) => kept.into(),
        (Ok(_), Err(e)) => Verified::unread(format!(
            "whether a port forward is still recorded on port {port} could not be read: {e}"
        )),
        (Ok(_), Ok(Some(pid))) => Verified::differs(
            Cause::Smix,
            ReadValue::of(pid.into()),
            format!(
                "the ledger still records a port forward on port {port} (pid {pid}) after the stop"
            ),
        ),
        (Ok(seen), Ok(None)) => seen.into(),
    };
    (Some(after), verified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use smix_runner_wire::ReadOutcome;

    fn runner_gone() -> (Option<Object>, Verified) {
        (
            Some(fields!({ "port": 22095, "recorded": false, "answers": false })),
            Verified::read_in_a_test(),
        )
    }

    #[test]
    fn a_stop_is_verified_only_when_no_forward_is_recorded_afterwards() {
        let (after, verified) = gone(runner_gone(), 22095, Ok(None));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            serde_json::Value::Object(after.expect("read")),
            json!({ "port": 22095, "recorded": false, "answers": false, "forward": null })
        );

        let (after, verified) = gone(runner_gone(), 22095, Ok(Some(4242)));
        assert_eq!(after.expect("read")["forward"], 4242);
        assert!(
            verified.read_outcome() == ReadOutcome::Differs
                && verified
                    .why()
                    .is_some_and(|why| why.contains("pid 4242") && why.contains("port 22095")),
            "{verified:?}"
        );

        let (after, verified) = gone(runner_gone(), 22095, Err("not JSON".into()));
        assert!(after.expect("read")["forward"].is_null());
        assert!(
            verified.read_outcome() == ReadOutcome::Unread
                && verified.why().is_some_and(|why| why.contains("not JSON")),
            "{verified:?}"
        );
    }

    #[test]
    fn what_the_runner_s_side_found_wrong_is_said_first() {
        let runner_left = (
            Some(fields!({ "port": 22095, "recorded": true, "answers": false })),
            Verified::differs(
                Cause::Smix,
                ReadValue::flag(true),
                "the ledger still records a runner",
            ),
        );
        let (_, verified) = gone(runner_left, 22095, Ok(Some(4242)));
        assert_eq!(
            verified,
            Verified::differs(
                Cause::Smix,
                ReadValue::flag(true),
                "the ledger still records a runner"
            )
        );
        let unread = (None, Verified::unread("the ledger could not be read"));
        let (after, _) = gone(unread, 22095, Ok(None));
        assert!(after.is_none());
    }
}

//! What is read after a teardown that named its iOS device. The port is
//! asked last, and not at all when the ledgers record another device on it.

use super::{Object, ReadValue, Verified, stopped};
use smix_capsule::runner::HealthRead;
use smix_capsule::runner_rows::{Beside, RowKind};
use smix_error::Cause;

/// The process a teardown was to end, asked again after it.
pub(super) struct Ended {
    pub(super) what: RowKind,
    pub(super) pid: u32,
    pub(super) runs: Result<bool, String>,
}

/// The ledgers after the stop.
pub(super) struct Now {
    /// The port of the runner the device's ledger still records.
    pub(super) runner: Option<u16>,
    /// The pid of the forward it still records.
    pub(super) forward: Option<u32>,
    /// Who else is recorded on the port.
    pub(super) beside: Option<Beside>,
}

pub(super) fn stopped_by_device(
    id: &str,
    port: u16,
    was: Option<Ended>,
    now: Result<Now, String>,
    health: impl Fn(u16) -> HealthRead,
) -> (Option<Object>, Verified) {
    let now = match now {
        Ok(now) => now,
        Err(e) => return stopped(Some(port), Err(e), health),
    };
    let asked = now.beside.is_none().then_some(port);
    let (after, verified) = stopped(asked, Ok(now.runner), health);
    let after = after.map(|mut after| {
        after.insert("port".into(), port.into());
        after
    });
    if now.runner.is_some() {
        return (after, verified);
    }
    if let Some(pid) = now.forward {
        let said = forward_still_recorded(port, pid);
        return (after, said);
    }
    let ended = match was {
        Some(Ended {
            pid,
            runs: Ok(true),
            ..
        }) => {
            let said = format!("the process recorded for {id} (pid {pid}) still runs");
            return (
                after,
                Verified::differs(Cause::Host, ReadValue::of(true.into()), said),
            );
        }
        Some(Ended {
            pid, runs: Err(e), ..
        }) => {
            return (
                after,
                Verified::unread(format!(
                    "whether the process recorded for {id} (pid {pid}) still runs could not be \
                     read: {e}"
                )),
            );
        }
        Some(Ended {
            what: RowKind::Runner,
            runs: Ok(false),
            ..
        }) => format!(
            " The runner process recorded for {id} has ended and its row is gone from the ledger."
        ),
        Some(Ended {
            what: RowKind::PortForward,
            runs: Ok(false),
            ..
        }) => format!(
            " The port forward recorded for {id} has ended and its row is gone from the ledger."
        ),
        None => String::new(),
    };
    match now.beside {
        Some(beside) => {
            let said = format!("{}{ended}", beside.cannot_speak(port));
            (after, Verified::unread(said))
        }
        None => (after, verified),
    }
}

/// The finding for a forward the ledger still names after the stop.
pub(crate) fn forward_still_recorded(port: u16, pid: u32) -> Verified {
    Verified::differs(
        Cause::Smix,
        ReadValue::of(pid.into()),
        format!(
            "the ledger still records a port forward on port {port} (pid {pid}) after the stop"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use smix_capsule::runner_rows::OtherRow;
    use smix_runner_wire::ReadOutcome;

    const PORT: u16 = 22095;

    fn now(runner: Option<u16>, forward: Option<u32>, shared: bool) -> Now {
        Now {
            runner,
            forward,
            beside: shared.then(|| {
                Beside::Row(OtherRow {
                    device: "DEVICE-B".into(),
                    what: RowKind::Runner,
                    pid: 4200,
                    unasked: None,
                })
            }),
        }
    }

    fn ended(what: RowKind, runs: Result<bool, String>) -> Option<Ended> {
        Some(Ended {
            what,
            pid: 4100,
            runs,
        })
    }

    /// After a stop on a port another device is recorded on: asking it panics.
    fn beside_b(
        was: Option<Ended>,
        runner: Option<u16>,
        forward: Option<u32>,
    ) -> (Object, Verified) {
        let now = now(runner, forward, true);
        let (after, verified) = stopped_by_device("DEVICE-A", PORT, was, Ok(now), |port| {
            panic!("port {port} was asked")
        });
        (after.expect("the ledger was read"), verified)
    }

    fn said(verified: &Verified) -> (ReadOutcome, &str) {
        (verified.read_outcome(), verified.why().unwrap_or(""))
    }

    #[test]
    fn a_port_another_device_is_recorded_on_is_not_asked() {
        for (what, last) in [
            (RowKind::Runner, "The runner process recorded for DEVICE-A"),
            (
                RowKind::PortForward,
                "The port forward recorded for DEVICE-A",
            ),
        ] {
            let (after, verified) = beside_b(ended(what, Ok(false)), None, None);
            assert_eq!(
                serde_json::Value::Object(after),
                json!({ "port": PORT, "recorded": false, "answers": null })
            );
            let sentence = format!(
                "the port could not speak for this runner: the ledger also records DEVICE-B's \
                 runner on port {PORT} (pid 4200, running), so what answers there was not asked. \
                 {last} has ended and its row is gone from the ledger."
            );
            assert_eq!(said(&verified), (ReadOutcome::Unread, sentence.as_str()));
        }
    }

    // red when the neighbour on the port is said over what the device's own
    // ledger and process say
    #[test]
    fn a_row_or_a_process_of_the_device_s_own_is_said_before_the_other_one() {
        let gone = || ended(RowKind::Runner, Ok(false));
        let (after, verified) = beside_b(gone(), Some(PORT), Some(4300));
        assert_eq!(
            (&after["recorded"], &after["port"]),
            (&json!(true), &json!(PORT))
        );
        let (outcome, why) = said(&verified);
        assert_eq!(outcome, ReadOutcome::Differs);
        assert!(why.contains("still records a runner on port"), "{why}");

        let (_, verified) = beside_b(gone(), None, Some(4300));
        let (outcome, why) = said(&verified);
        assert_eq!(outcome, ReadOutcome::Differs);
        assert!(
            why.contains("still records a port forward") && why.contains("4300"),
            "{why}"
        );

        let (_, verified) = beside_b(ended(RowKind::Runner, Ok(true)), None, None);
        assert_eq!(
            said(&verified),
            (
                ReadOutcome::Differs,
                "the process recorded for DEVICE-A (pid 4100) still runs"
            )
        );
        let unasked = ended(RowKind::Runner, Err("`ps` did not run".into()));
        let (_, verified) = beside_b(unasked, None, None);
        let (outcome, why) = said(&verified);
        assert_eq!(outcome, ReadOutcome::Unread);
        assert!(
            why.ends_with("still runs could not be read: `ps` did not run"),
            "{why}"
        );
    }

    #[test]
    fn a_device_alone_on_its_port_has_the_port_asked_and_its_process_too() {
        let alone = |runs| {
            let was = ended(RowKind::Runner, Ok(runs));
            stopped_by_device("DEVICE-A", PORT, was, Ok(now(None, None, false)), |_| {
                HealthRead::Refused
            })
        };
        let (after, verified) = alone(false);
        assert_eq!(after.expect("read")["answers"], false);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(alone(true).1.read_outcome(), ReadOutcome::Differs);
        let (after, verified) =
            stopped_by_device("DEVICE-A", PORT, None, Err("EIO".into()), |_| {
                HealthRead::Refused
            });
        assert!(after.is_none());
        assert_eq!(verified.read_outcome(), ReadOutcome::Unread);
    }

    #[test]
    fn a_process_still_running_after_the_stop_fails_the_down() {
        let was = ended(RowKind::Runner, Ok(true));
        let (_, verified) =
            stopped_by_device("DEVICE-A", PORT, was, Ok(now(None, None, false)), |_| {
                HealthRead::Refused
            });
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::RUNNER_DOWN.done(None, verified),
            "runner down",
        );
    }
}

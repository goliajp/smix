//! What a `runner up` that failed left recorded: the ledger row this
//! command wrote and did not take back is how what still runs is found.

use super::{Object, device};
use crate::outcome::{Outcome, Verified, changes, fields};
use smix_error::Cause;
use smix_lease::ProcIdentity;

/// A runner row as the ledger holds it: its port and the process it names.
pub(crate) type Row = Result<Option<(u16, ProcIdentity)>, String>;

/// What the ledger said of a runner for a device before and after a
/// bring-up that failed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Left {
    /// No row: nothing this command started is recorded.
    Nothing,
    /// The row that was there before the command, unchanged: not this
    /// command's.
    AsBefore,
    /// A row the command wrote and did not take back.
    Runner { port: u16, pid: u32 },
    /// The ledger could not be read after the failure.
    Unread(String),
}

/// Compare the row read before the bring-up with the one read after it.
pub(crate) fn left(was: &Row, now: Row) -> Left {
    match (was, now) {
        (_, Err(e)) => Left::Unread(e),
        (_, Ok(None)) => Left::Nothing,
        (Ok(Some(was)), Ok(Some(now))) if *was == now => Left::AsBefore,
        (Ok(Some(_) | None) | Err(_), Ok(Some((port, proc)))) => Left::Runner {
            port,
            pid: proc.pid,
        },
    }
}

/// The `runnerLeft` field: the device, port and recorded pid of a runner
/// a failed bring-up left, and nothing when it left none.
pub(crate) fn runner_left(id: &str, left: &Left) -> Object {
    let named = match left {
        Left::Runner { port, pid } => {
            serde_json::json!({ "device": id, "port": port, "pid": pid })
        }
        // the ledger did not read: not known, which is not the same as none
        Left::Unread(why) => serde_json::json!({ "device": id, "unread": why }),
        Left::Nothing | Left::AsBefore => serde_json::Value::Null,
    };
    fields!({ "runnerLeft": named })
}

/// The result of a `runner up` on `id` that failed with `why`.
pub(crate) fn runner_up_failed(id: &str, why: String, left: &Left) -> Outcome {
    changes::RUNNER_UP
        .done(device(id), Verified::No(why.clone()))
        .failed(Cause::Unknown, why)
        .noted()
        .with(&runner_left(id, left))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proc(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: "Thu Dec 10 10:00:00 2026".into(),
            cmd: "adb shell am instrument".into(),
        }
    }

    #[test]
    fn a_row_the_command_wrote_and_kept_is_named_and_one_from_before_is_not() {
        for (was, now, expected) in [
            (Ok(None), Ok(None), Left::Nothing),
            (Ok(Some((28080, proc(7)))), Ok(None), Left::Nothing),
            (
                Ok(None),
                Ok(Some((28080, proc(7)))),
                Left::Runner {
                    port: 28080,
                    pid: 7,
                },
            ),
            (
                Ok(Some((28080, proc(7)))),
                Ok(Some((28080, proc(7)))),
                Left::AsBefore,
            ),
            (
                Ok(Some((28080, proc(7)))),
                Ok(Some((28080, proc(9)))),
                Left::Runner {
                    port: 28080,
                    pid: 9,
                },
            ),
            (
                Err("unreadable before".into()),
                Ok(Some((28080, proc(9)))),
                Left::Runner {
                    port: 28080,
                    pid: 9,
                },
            ),
            (
                Ok(None),
                Err("unreadable after".into()),
                Left::Unread("unreadable after".into()),
            ),
        ] {
            assert_eq!(left(&was, now.clone()), expected, "{was:?} -> {now:?}");
        }
    }

    #[test]
    fn the_field_names_device_port_and_pid_only_for_a_runner_left() {
        let named = runner_left(
            "emulator-5998",
            &Left::Runner {
                port: 28080,
                pid: 7,
            },
        );
        assert_eq!(
            serde_json::Value::Object(named),
            json!({ "runnerLeft": { "device": "emulator-5998", "port": 28080, "pid": 7 } })
        );
        assert_eq!(
            serde_json::Value::Object(runner_left("emulator-5998", &Left::Unread("x".into()))),
            json!({ "runnerLeft": { "device": "emulator-5998", "unread": "x" } })
        );
        for none in [Left::Nothing, Left::AsBefore] {
            assert_eq!(
                serde_json::Value::Object(runner_left("emulator-5998", &none)),
                json!({ "runnerLeft": null }),
                "{none:?}"
            );
        }
    }
}

//! What the host reads after a runner, a capsule or a teardown changed
//! what this machine holds, and what that read says about the change.

use crate::outcome::{Device, Verified, changes, fields};
use smix_capsule::runner::HealthRead;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use std::path::Path;

mod forward;
pub(crate) mod left;
pub(crate) mod runner;
pub(crate) use forward::Forward;
pub(crate) use runner::{Cycle, Runner};

pub(crate) type Object = serde_json::Map<String, serde_json::Value>;

/// The device a host command acted on, for its result. `id` is one the
/// command resolved, so its kind is the registry's, and for one that is
/// not registered the only two an unregistered id can have.
pub(crate) fn device(id: &str) -> Option<Device> {
    Some(Device {
        id: id.to_string(),
        kind: crate::device_kind_of(id),
    })
}

/// The device whose runner this machine's ledgers record on `port`, for
/// a command that was given only the port: none when no ledger or more
/// than one names it, or when the ledgers could not be read.
pub(crate) fn device_on(port: u16) -> Option<Device> {
    let leases = smix_capsule::runner::machine_leases().ok()?;
    let mut on = Vec::new();
    for id in leases.device_ids().ok()? {
        let recorded = runner::recorded_runner(&leases, &id).ok()?;
        if recorded.is_some_and(|(found, _)| found == port) {
            on.push(id);
        }
    }
    match on.as_slice() {
        [id] => device(id),
        _ => None,
    }
}

/// A rehearsal's `verified`: it changed nothing there is to read.
pub(crate) fn rehearsed() -> Verified {
    Verified::unread("--dry-run changes nothing, so there is nothing to read back")
}

/// `runner install` left the runner's sources in `dir`.
pub(crate) fn runner_installed(dir: &Path) {
    let at = dir.display().to_string();
    let (after, verified) = match smix_runner_sources::read_installed_version(dir) {
        Err(e) => (
            None,
            Verified::unread(format!("the stamp in {at} could not be read: {e}")),
        ),
        Ok(stamp) => {
            let verified = match &stamp {
                _ if smix_runner_sources::stamp_is_current(stamp.as_deref()) => {
                    Verified::read_as_asked(&stamp)
                }
                Some(other) => Verified::differs(
                    Cause::Host,
                    ReadValue::of(other.as_str().into()),
                    format!("{at} holds the stamp {other:?}, which is not this smix's"),
                ),
                None => Verified::differs(
                    Cause::Host,
                    ReadValue::flag(false),
                    format!("{at} holds no stamp after the install"),
                ),
            };
            (Some(fields!({ "path": at, "stamp": stamp })), verified)
        }
    };
    changes::RUNNER_INSTALL
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

/// `runner uninstall` removed the runner's package from `serial`.
pub(crate) fn runner_uninstalled(serial: &str) {
    let (after, verified) = match smix_capsule::runner_android::runner_installed(serial) {
        Err(e) => (
            None,
            Verified::unread(format!(
                "whether the runner's package is still on {serial} could not be read: {e}"
            )),
        ),
        Ok(true) => (
            Some(fields!({ "installed": true })),
            Verified::differs(
                Cause::Device,
                ReadValue::of(true.into()),
                format!("the runner's package is still listed on {serial}"),
            ),
        ),
        Ok(listed @ false) => (
            Some(fields!({ "installed": listed })),
            Verified::read_as_asked(&listed),
        ),
    };
    changes::RUNNER_UNINSTALL
        .done(device(serial), verified)
        .after_read(after.as_ref())
        .print();
}

/// What a capsule's record and its runner's port say after `capsule up`
/// (`up` true) or `capsule down`. `port` is the runner's when known, and
/// the reason when the record that names it could not be read.
pub(crate) fn capsule(
    up: bool,
    port: Result<Option<u16>, String>,
    recorded: Result<Option<u16>, String>,
    health: impl Fn(u16) -> HealthRead,
) -> (Option<Object>, Verified) {
    let port = match port {
        Ok(port) => port,
        Err(e) => {
            return (
                None,
                Verified::unread(format!(
                    "the capsule's record could not be read before the change, so its \
                     runner's port was never asked: {e}"
                )),
            );
        }
    };
    let record = match recorded {
        Ok(record) => record,
        Err(e) => {
            return (
                None,
                Verified::unread(format!("the capsule's record could not be read: {e}")),
            );
        }
    };
    let heard = port.map(health);
    let serves = heard.as_ref().and_then(runner::answers);
    let after =
        fields!({ "active": record.is_some(), "runnerPort": record.or(port), "answers": serves });
    let verified = match (up, record, heard) {
        (true, None, _) => Verified::differs(
            Cause::Smix,
            ReadValue::of(record.is_some().into()),
            "no capsule is recorded for the device",
        ),
        (true, Some(at), _) if Some(at) != port => Verified::differs(
            Cause::Smix,
            ReadValue::of(at.into()),
            format!("the capsule's record names runner port {at}, not the one asked for"),
        ),
        (true, Some(_), Some(heard @ HealthRead::Answers)) => Verified::read_as_asked(&heard),
        (true, Some(at), Some(HealthRead::Refused) | None) => Verified::differs(
            Cause::Host,
            ReadValue::flag(false),
            format!("nothing answered /health on port {at}"),
        ),
        (true, Some(at), Some(HealthRead::Inconclusive(why))) => {
            Verified::unread(format!("port {at} did not answer /health: {why}"))
        }
        (false, Some(_), _) => Verified::differs(
            Cause::Smix,
            ReadValue::of(record.is_some().into()),
            "the capsule's record is still there",
        ),
        (false, None, Some(HealthRead::Answers)) => Verified::differs(
            Cause::Host,
            ReadValue::of(true.into()),
            "something still answers /health on the capsule's runner port".to_string(),
        ),
        (false, None, Some(HealthRead::Inconclusive(why))) => Verified::unread(format!(
            "whether anything still listens on the capsule's runner port could not be told: {why}"
        )),
        (false, None, heard @ (Some(HealthRead::Refused) | None)) => {
            Verified::read_as_asked(&heard)
        }
    };
    (Some(after), verified)
}

/// `/health` on the port of `udid`'s capsule once its runner was stopped;
/// not asked when the ledgers record another device there.
pub(crate) fn health_after_capsule_down(udid: &str, port: u16) -> HealthRead {
    let leases = match smix_capsule::runner::machine_leases() {
        Ok(leases) => leases,
        Err(e) => return HealthRead::Inconclusive(e),
    };
    match smix_capsule::runner_rows::live_on_port_except(&leases, port, udid).first() {
        Some(beside) => HealthRead::Inconclusive(beside.not_asked(port)),
        None => smix_capsule::runner::read_health(port),
    }
}

/// The runner port a capsule's record names for `udid`.
pub(crate) fn capsule_port(root: &Path, udid: &str) -> Result<Option<u16>, String> {
    crate::capsule::read_state(root, udid)
        .map(|state| state.map(|s| s.runner_port))
        .map_err(|e| e.to_string())
}

/// What `smix down` left, asked the way its first step asks: the ledgers
/// a second sweep would still have to settle, and beside them the ones
/// it left to a live process that holds the device.
pub(crate) fn swept(left: Result<crate::down::Left, String>) -> (Option<Object>, Verified) {
    match left {
        Err(e) => (
            None,
            Verified::unread(format!(
                "the ledgers could not be read after the sweep: {e}"
            )),
        ),
        Ok(left) => {
            let verified = if left.open.is_empty() {
                Verified::read_as_asked(&left.open)
            } else {
                Verified::differs(
                    Cause::Smix,
                    ReadValue::of(serde_json::json!(left.open)),
                    format!(
                        "{} ledger(s) are still open after the sweep: {}",
                        left.open.len(),
                        left.open.join(", ")
                    ),
                )
            };
            (
                Some(fields!({ "ledgers": left.open, "held": left.held })),
                verified,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::down::Left;
    use serde_json::json;

    fn why(verified: &Verified) -> &str {
        verified.why().expect("verified")
    }

    fn read(after: Option<Object>) -> serde_json::Value {
        serde_json::Value::Object(after.expect("something was read"))
    }

    #[test]
    fn a_capsule_is_up_by_its_record_and_its_runner_and_down_by_neither() {
        let at = || Ok(Some(22087));
        let (after, verified) = capsule(true, at(), Ok(Some(22087)), |_| HealthRead::Answers);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "active": true, "runnerPort": 22087, "answers": true })
        );
        let (_, verified) = capsule(true, at(), Ok(None), |_| HealthRead::Answers);
        assert!(why(&verified).contains("no capsule is recorded"));
        let (_, verified) = capsule(true, at(), Ok(Some(22087)), |_| HealthRead::Refused);
        assert!(why(&verified).contains("nothing answered /health on port 22087"));

        let (after, verified) = capsule(false, at(), Ok(None), |_| HealthRead::Refused);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(read(after)["active"], false);
        let (_, verified) = capsule(false, at(), Ok(Some(22087)), |_| HealthRead::Refused);
        assert!(why(&verified).contains("record is still there"));
        let (_, verified) = capsule(false, at(), Ok(None), |_| HealthRead::Answers);
        assert!(why(&verified).contains("still answers"));
        // nothing was active: no port to ask
        let (_, verified) = capsule(false, Ok(None), Ok(None), |_| panic!("no port to ask"));
        assert_eq!(verified, Verified::read_in_a_test());
    }

    #[test]
    fn a_capsule_s_port_that_was_not_heard_from_settles_nothing() {
        let silent = |_| HealthRead::Inconclusive("no status line within 2s".into());
        let (after, verified) = capsule(false, Ok(Some(22087)), Ok(None), silent);
        assert!(why(&verified).contains("could not be told: no status line"));
        assert!(read(after)["answers"].is_null());
        let (_, verified) = capsule(true, Ok(Some(22087)), Ok(Some(22087)), silent);
        assert!(why(&verified).contains("port 22087 did not answer /health: no status line"));

        // the record that names the port could not be read before the down
        let (after, verified) = capsule(false, Err("not JSON".into()), Ok(None), |_| {
            panic!("no port to ask")
        });
        assert!(after.is_none());
        let said = why(&verified);
        assert!(
            said.contains("before the change") && said.contains("not JSON"),
            "{said}"
        );
    }

    #[test]
    fn a_sweep_is_read_back_by_the_ledgers_it_would_settle_again() {
        let left = |open: &[&str], held: &[&str]| {
            let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
            Ok(Left {
                open: owned(open),
                held: owned(held),
            })
        };
        let (after, verified) = swept(left(&[], &[]));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(read(after), json!({ "ledgers": [], "held": [] }));
        let (after, verified) = swept(left(&["UDID-1"], &[]));
        assert!(why(&verified).contains("1 ledger(s) are still open"));
        assert_eq!(read(after), json!({ "ledgers": ["UDID-1"], "held": [] }));
        // a device somebody else holds was left on purpose, and is named
        let (after, verified) = swept(left(&[], &["UDID-2"]));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(read(after), json!({ "ledgers": [], "held": ["UDID-2"] }));
        let (after, verified) = swept(Err("EIO".into()));
        assert!(after.is_none());
        assert!(why(&verified).contains("EIO"));
    }

    #[test]
    fn a_capsule_not_recorded_after_its_start_fails_it() {
        let (_, verified) = capsule(true, Ok(Some(22087)), Ok(None), |_| HealthRead::Answers);
        crate::outcome::held::result_fails_on_what_it_read(
            changes::CAPSULE_UP.done(None, verified),
            "capsule up",
        );
    }
}

//! What the host reads after a runner, a capsule or a teardown changed
//! what this machine holds, and what that read says about the change.

use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};
use smix_capsule::runner_state::{Lookup, find};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::path::Path;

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

/// A rehearsal's `verified`: it changed nothing there is to read.
pub(crate) fn rehearsed() -> Verified {
    Verified::No("--dry-run changes nothing, so there is nothing to read back".into())
}

/// Print `result`, with what was read afterwards when something was.
pub(crate) fn print(result: Outcome, after: Option<Object>) {
    match after {
        Some(read) => result.after(&read).print(),
        None => result.print(),
    }
}

/// The port of the runner `id`'s ledger records, whether or not the
/// process it names still runs.
pub(crate) fn runner_row(leases: &LeaseDir, id: &str) -> Result<Option<u16>, String> {
    let lease = smix_lease::store::read(leases, id).map_err(|e| e.to_string())?;
    Ok(lease.and_then(|l| {
        l.known_resources().find_map(|r| {
            if let Resource::Runner { port, .. } | Resource::AndroidRunner { port, .. } = r {
                Some(*port)
            } else {
                None
            }
        })
    }))
}

/// What the ledger and the port say of a runner brought up on `asked`.
pub(crate) fn serving(
    asked: u16,
    recorded: Result<Option<u16>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let port = match recorded {
        Ok(port) => port,
        Err(e) => {
            return (
                None,
                Verified::No(format!(
                    "the ledger could not be read after the runner came up: {e}"
                )),
            );
        }
    };
    let up = answers(port.unwrap_or(asked));
    let after =
        fields!({ "port": port.unwrap_or(asked), "recorded": port.is_some(), "answers": up });
    let verified = match port {
        None => Verified::No(format!(
            "the ledger records no runner for the device after one came up on port {asked}"
        )),
        Some(port) if port != asked => Verified::No(format!(
            "the ledger records the runner on port {port}, not on {asked}"
        )),
        Some(port) if !up => Verified::No(format!(
            "nothing answered /health on port {port} after the runner came up"
        )),
        Some(_) => Verified::Yes,
    };
    (Some(after), verified)
}

/// What the ledger and the port say of a runner that was stopped. `port`
/// is where it answered before, when anything said.
pub(crate) fn stopped(
    port: Option<u16>,
    recorded: Result<Option<u16>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let row = match recorded {
        Ok(row) => row,
        Err(e) => {
            return (
                None,
                Verified::No(format!(
                    "the ledger could not be read after the runner was stopped: {e}"
                )),
            );
        }
    };
    let up = port.map(answers);
    let after = fields!({ "port": port, "recorded": row.is_some(), "answers": up });
    let verified = match (row, port, up) {
        (Some(still), _, _) => Verified::No(format!(
            "the ledger still records a runner on port {still} after it was stopped"
        )),
        (None, Some(port), Some(true)) => Verified::No(format!(
            "something still answers /health on port {port} after the runner was stopped"
        )),
        (None, _, _) => Verified::Yes,
    };
    (Some(after), verified)
}

fn leases() -> Result<LeaseDir, String> {
    smix_capsule::runner::machine_leases()
}

/// The runner row for `id`, or with no device the one on `port`: the
/// device it is recorded for, and its port.
fn row(id: Option<&str>, port: Option<u16>) -> Result<Option<(String, u16)>, String> {
    let leases = leases()?;
    match (id, port) {
        (Some(id), _) => Ok(runner_row(&leases, id)?.map(|port| (id.to_string(), port))),
        (None, Some(port)) => Ok(find(&leases, Lookup::Port(port))?.map(|st| (st.udid, st.port))),
        (None, None) => Ok(None),
    }
}

/// `runner up` brought a runner up for `id` on `port`.
pub(crate) fn runner_up(id: &str, port: u16) {
    let recorded = row(Some(id), None).map(|r| r.map(|(_, port)| port));
    let (after, verified) = serving(port, recorded, smix_capsule::runner::health_ok);
    print(changes::RUNNER_UP.done(device(id), verified), after);
}

/// `runner cycle` restarted the runner on `port`, `id`'s when one was named.
pub(crate) fn runner_cycled(id: Option<&str>, port: u16) {
    let recorded = row(id, Some(port));
    let on = match (&recorded, id) {
        (_, Some(id)) => device(id),
        (Ok(Some((id, _))), None) => device(id),
        (Ok(None) | Err(_), None) => None,
    };
    let recorded = recorded.map(|r| r.map(|(_, port)| port));
    let (after, verified) = serving(port, recorded, smix_capsule::runner::health_ok);
    print(changes::RUNNER_CYCLE.done(on, verified), after);
}

/// The runner `runner down` is about to stop: its device when one was
/// named or the ledger names one, and the port it answers on.
pub(crate) struct Runner {
    pub(crate) id: Option<String>,
    pub(crate) port: Option<u16>,
    /// Whether the command line named the device.
    named: bool,
}

impl Runner {
    /// Read before the stop, since the stop deletes the row that says it.
    pub(crate) fn before(id: Option<&str>, port: Option<u16>) -> Self {
        let recorded = row(id, port).ok().flatten();
        Self {
            id: id
                .map(str::to_string)
                .or_else(|| recorded.as_ref().map(|(id, _)| id.clone())),
            port: port.or(recorded.map(|(_, port)| port)),
            named: id.is_some(),
        }
    }

    /// `runner down` stopped it.
    pub(crate) fn stopped(self) {
        let by = if self.named { self.id.as_deref() } else { None };
        let recorded = row(by, self.port).map(|r| r.map(|(_, port)| port));
        let (after, verified) = stopped(self.port, recorded, smix_capsule::runner::health_ok);
        let on = self.id.as_deref().and_then(device);
        print(changes::RUNNER_DOWN.done(on, verified), after);
    }
}

/// `runner install` left the runner's sources in `dir`.
pub(crate) fn runner_installed(dir: &Path) {
    let at = dir.display().to_string();
    let (after, verified) = match smix_runner_sources::read_installed_version(dir) {
        Err(e) => (
            None,
            Verified::No(format!("the stamp in {at} could not be read: {e}")),
        ),
        Ok(stamp) => {
            let verified = match &stamp {
                _ if smix_runner_sources::stamp_is_current(stamp.as_deref()) => Verified::Yes,
                Some(other) => Verified::No(format!(
                    "{at} holds the stamp {other:?}, which is not this smix's"
                )),
                None => Verified::No(format!("{at} holds no stamp after the install")),
            };
            (Some(fields!({ "path": at, "stamp": stamp })), verified)
        }
    };
    print(changes::RUNNER_INSTALL.done(None, verified), after);
}

/// `runner uninstall` removed the runner's package from `serial`.
pub(crate) fn runner_uninstalled(serial: &str) {
    let (after, verified) = match smix_capsule::runner_android::runner_installed(serial) {
        Err(e) => (
            None,
            Verified::No(format!(
                "whether the runner's package is still on {serial} could not be read: {e}"
            )),
        ),
        Ok(true) => (
            Some(fields!({ "installed": true })),
            Verified::No(format!("the runner's package is still listed on {serial}")),
        ),
        Ok(false) => (Some(fields!({ "installed": false })), Verified::Yes),
    };
    print(
        changes::RUNNER_UNINSTALL.done(device(serial), verified),
        after,
    );
}

/// What a capsule's record and its runner's port say after `capsule up`
/// (`up` true) or `capsule down`. `port` is the runner's, when known.
pub(crate) fn capsule(
    up: bool,
    port: Option<u16>,
    recorded: Result<Option<u16>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let record = match recorded {
        Ok(record) => record,
        Err(e) => {
            return (
                None,
                Verified::No(format!("the capsule's record could not be read: {e}")),
            );
        }
    };
    let serves = port.map(answers);
    let after =
        fields!({ "active": record.is_some(), "runnerPort": record.or(port), "answers": serves });
    let verified = match (up, record, serves) {
        (true, None, _) => Verified::No("no capsule is recorded for the device".into()),
        (true, Some(at), _) if Some(at) != port => Verified::No(format!(
            "the capsule's record names runner port {at}, not the one asked for"
        )),
        (true, Some(at), Some(false) | None) => {
            Verified::No(format!("nothing answered /health on port {at}"))
        }
        (true, Some(_), Some(true)) => Verified::Yes,
        (false, Some(_), _) => Verified::No("the capsule's record is still there".into()),
        (false, None, Some(true)) => {
            Verified::No("something still answers /health on the capsule's runner port".to_string())
        }
        (false, None, Some(false) | None) => Verified::Yes,
    };
    (Some(after), verified)
}

/// The runner port a capsule's record names for `udid`.
pub(crate) fn capsule_port(root: &Path, udid: &str) -> Result<Option<u16>, String> {
    crate::capsule::read_state(root, udid)
        .map(|state| state.map(|s| s.runner_port))
        .map_err(|e| e.to_string())
}

/// What `smix down` left, asked the way its first step asks: the ledgers
/// a second sweep would still have to settle.
pub(crate) fn swept(left: Result<Vec<String>, String>) -> (Option<Object>, Verified) {
    match left {
        Err(e) => (
            None,
            Verified::No(format!(
                "the ledgers could not be read after the sweep: {e}"
            )),
        ),
        Ok(left) if left.is_empty() => (Some(fields!({ "ledgers": left })), Verified::Yes),
        Ok(left) => {
            let why = format!(
                "{} ledger(s) are still open after the sweep: {}",
                left.len(),
                left.join(", ")
            );
            (Some(fields!({ "ledgers": left })), Verified::No(why))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn why(verified: &Verified) -> &str {
        match verified {
            Verified::No(why) => why,
            Verified::Yes => panic!("verified"),
        }
    }

    fn read(after: Option<Object>) -> serde_json::Value {
        serde_json::Value::Object(after.expect("something was read"))
    }

    #[test]
    fn a_runner_is_up_when_its_row_names_the_port_and_the_port_answers() {
        let (after, verified) = serving(22087, Ok(Some(22087)), |_| true);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(
            read(after),
            json!({ "port": 22087, "recorded": true, "answers": true })
        );

        let (after, verified) = serving(22087, Ok(Some(22091)), |_| true);
        assert!(why(&verified).contains("on port 22091, not on 22087"));
        assert_eq!(read(after)["port"], 22091);

        let (_, verified) = serving(22087, Ok(Some(22087)), |_| false);
        assert!(why(&verified).contains("nothing answered /health on port 22087"));

        let (after, verified) = serving(22087, Ok(None), |_| true);
        assert!(why(&verified).contains("records no runner"));
        assert_eq!(read(after)["recorded"], false);

        let (after, verified) = serving(22087, Err("not JSON".into()), |_| true);
        assert!(after.is_none());
        assert!(why(&verified).contains("not JSON"));
    }

    #[test]
    fn a_runner_is_down_when_its_row_is_gone_and_its_port_is_silent() {
        let (after, verified) = stopped(Some(22087), Ok(None), |_| false);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(
            read(after),
            json!({ "port": 22087, "recorded": false, "answers": false })
        );

        let (_, verified) = stopped(Some(22087), Ok(Some(22087)), |_| false);
        assert!(why(&verified).contains("still records a runner on port 22087"));

        let (after, verified) = stopped(Some(22087), Ok(None), |_| true);
        assert!(why(&verified).contains("still answers /health on port 22087"));
        assert_eq!(read(after)["answers"], true);

        // an Android runner with no row before: no port to ask
        let (after, verified) = stopped(None, Ok(None), |_| panic!("no port to ask"));
        assert_eq!(verified, Verified::Yes);
        assert_eq!(
            read(after),
            json!({ "port": null, "recorded": false, "answers": null })
        );

        let (_, verified) = stopped(Some(22087), Err("EIO".into()), |_| false);
        assert!(why(&verified).contains("EIO"));
    }

    #[test]
    fn a_capsule_is_up_by_its_record_and_its_runner_and_down_by_neither() {
        let (after, verified) = capsule(true, Some(22087), Ok(Some(22087)), |_| true);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(
            read(after),
            json!({ "active": true, "runnerPort": 22087, "answers": true })
        );
        let (_, verified) = capsule(true, Some(22087), Ok(None), |_| true);
        assert!(why(&verified).contains("no capsule is recorded"));
        let (_, verified) = capsule(true, Some(22087), Ok(Some(22087)), |_| false);
        assert!(why(&verified).contains("nothing answered /health on port 22087"));

        let (after, verified) = capsule(false, Some(22087), Ok(None), |_| false);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(read(after)["active"], false);
        let (_, verified) = capsule(false, Some(22087), Ok(Some(22087)), |_| false);
        assert!(why(&verified).contains("record is still there"));
        let (_, verified) = capsule(false, Some(22087), Ok(None), |_| true);
        assert!(why(&verified).contains("still answers"));
        // nothing was active: no port to ask
        let (_, verified) = capsule(false, None, Ok(None), |_| panic!("no port to ask"));
        assert_eq!(verified, Verified::Yes);
    }

    #[test]
    fn a_sweep_is_read_back_by_the_ledgers_it_would_settle_again() {
        let (after, verified) = swept(Ok(Vec::new()));
        assert_eq!(verified, Verified::Yes);
        assert_eq!(read(after), json!({ "ledgers": [] }));
        let (after, verified) = swept(Ok(vec!["UDID-1".into()]));
        assert!(why(&verified).contains("1 ledger(s) are still open"));
        assert_eq!(read(after), json!({ "ledgers": ["UDID-1"] }));
        let (after, verified) = swept(Err("EIO".into()));
        assert!(after.is_none());
        assert!(why(&verified).contains("EIO"));
    }
}

//! What the host reads after a runner was started, restarted or stopped.

use super::{Object, device};
use crate::outcome::{Device, Verified, changes, fields, looked};
use smix_capsule::runner::HealthRead;
use smix_capsule::runner_state::{Lookup, find};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};

/// What a port's `/health` puts in a result: `true` for a 200, `false`
/// for a refused connection, nothing for an answer that settles neither.
pub(crate) fn answers(heard: &HealthRead) -> Option<bool> {
    match heard {
        HealthRead::Answers => Some(true),
        HealthRead::Refused => Some(false),
        HealthRead::Inconclusive(_) => None,
    }
}

/// The runner `id`'s ledger records, whether or not the process it names
/// still runs: its port and that process.
pub(crate) fn recorded_runner(
    leases: &LeaseDir,
    id: &str,
) -> Result<Option<(u16, ProcIdentity)>, String> {
    let lease = smix_lease::store::read(leases, id).map_err(|e| e.to_string())?;
    Ok(lease.and_then(|l| {
        l.known_resources().find_map(|r| {
            if let Resource::Runner { port, proc, .. }
            | Resource::AndroidRunner { port, proc, .. } = r
            {
                Some((*port, proc.clone()))
            } else {
                None
            }
        })
    }))
}

/// The port of the runner `id`'s ledger records.
pub(crate) fn runner_row(leases: &LeaseDir, id: &str) -> Result<Option<u16>, String> {
    Ok(recorded_runner(leases, id)?.map(|(port, _)| port))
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
        Some(port) => Verified::read_as_asked(&(port, up)),
    };
    (Some(after), verified)
}

/// What the ledger and the port say of a runner that was cycled on
/// `asked`. `was` is the process its row named before the cycle. A cycle
/// that started a new process is read from the row naming another one; a
/// restart inside the same process changes nothing the host can read.
pub(crate) fn cycled(
    asked: u16,
    was: Result<Option<ProcIdentity>, String>,
    now: Result<Option<(u16, ProcIdentity)>, String>,
    answers: impl Fn(u16) -> bool,
) -> (Option<Object>, Verified) {
    let process = now.as_ref().ok().and_then(|n| n.as_ref()).map(|(_, p)| p);
    let process = process.cloned();
    let (after, verified) = serving(asked, now.map(|n| n.map(|(port, _)| port)), answers);
    let after = after.map(|mut after| {
        let (pid, started) = match &process {
            Some(p) => (Some(p.pid), Some(p.started_at.as_str())),
            None => (None, None),
        };
        after.insert("pid".into(), pid.into());
        after.insert("startedAt".into(), started.into());
        after
    });
    let verified = match (verified, was, process) {
        (Verified::No(why), _, _) => Verified::No(why),
        (Verified::Yes(_), Err(e), _) => Verified::No(format!(
            "the ledger could not be read before the cycle, so the runner there now \
             cannot be told from the one before: {e}"
        )),
        (Verified::Yes(_), Ok(None), _) | (Verified::Yes(_), Ok(Some(_)), None) => Verified::No(
            "the ledger recorded no runner process before the cycle to tell the one there now from"
                .into(),
        ),
        (Verified::Yes(_), Ok(Some(was)), Some(now))
            if was.pid == now.pid && was.started_at == now.started_at =>
        {
            Verified::No(format!(
                "the ledger names the same runner process as before the cycle (pid {}, started \
                 {}): the runner was restarted inside it, and neither the ledger nor /health \
                 carries anything such a restart changes, so it could not be told from no restart",
                now.pid, now.started_at
            ))
        }
        (read @ Verified::Yes(_), Ok(Some(_)), Some(_)) => read,
    };
    (after, verified)
}

/// What the ledger and the port say of a runner that was stopped. `port`
/// is where it answered before, when anything said.
pub(crate) fn stopped(
    port: Option<u16>,
    recorded: Result<Option<u16>, String>,
    health: impl Fn(u16) -> HealthRead,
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
    let heard = port.map(|port| (port, health(port)));
    let up = heard.as_ref().and_then(|(_, heard)| answers(heard));
    let after = fields!({ "port": port, "recorded": row.is_some(), "answers": up });
    let verified = match (row, heard) {
        (Some(still), _) => Verified::No(format!(
            "the ledger still records a runner on port {still} after it was stopped"
        )),
        (None, Some((port, HealthRead::Answers))) => Verified::No(format!(
            "something still answers /health on port {port} after the runner was stopped"
        )),
        (None, Some((port, HealthRead::Inconclusive(why)))) => Verified::No(format!(
            "whether anything still listens on port {port} could not be told: {why}"
        )),
        (None, heard @ (Some((_, HealthRead::Refused)) | None)) => Verified::read_as_asked(&heard),
    };
    (Some(after), verified)
}

/// [`stopped`] for an Android runner, with what the device said of the
/// runner's process: the host's port refuses once the forward is gone,
/// whether or not the process it led to still runs.
pub(crate) fn stopped_on_android(
    serial: &str,
    host_side: (Option<Object>, Verified),
    running: Result<bool, String>,
) -> (Option<Object>, Verified) {
    let (mut after, verified) = match host_side {
        (Some(after), verified) => (after, verified),
        (None, verified) => return (None, verified),
    };
    after.insert("running".into(), running.as_ref().ok().copied().into());
    let verified = match (verified, running) {
        (Verified::No(why), _) => Verified::No(why),
        (Verified::Yes(_), Err(e)) => Verified::No(format!(
            "whether the runner's process still runs on {serial} could not be read: {e}"
        )),
        (Verified::Yes(_), Ok(true)) => Verified::No(looked::for_the_bound(format_args!(
            "the runner's process is still running on {serial} after it was stopped,"
        ))),
        (read @ Verified::Yes(_), Ok(false)) => read,
    };
    (Some(after), verified)
}

fn leases() -> Result<LeaseDir, String> {
    smix_capsule::runner::machine_leases()
}

/// The runner row for `id`, or with no device the one on `port`: the
/// device it is recorded for, its port and the process it names.
fn row(id: Option<&str>, port: Option<u16>) -> Result<Option<(String, u16, ProcIdentity)>, String> {
    let leases = leases()?;
    let id = match (id, port) {
        (Some(id), _) => id.to_string(),
        (None, Some(port)) => match find(&leases, Lookup::Port(port))? {
            Some(st) => st.udid,
            None => return Ok(None),
        },
        (None, None) => return Ok(None),
    };
    Ok(recorded_runner(&leases, &id)?.map(|(port, proc)| (id, port, proc)))
}

/// The device whose runner this machine's ledgers record on `port`, for
/// a command that was given only the port: none when no ledger or more
/// than one names it, or when the ledgers could not be read.
pub(crate) fn device_on(port: u16) -> Option<Device> {
    let leases = leases().ok()?;
    let mut on = Vec::new();
    for id in leases.device_ids().ok()? {
        if runner_row(&leases, &id).ok()? == Some(port) {
            on.push(id);
        }
    }
    match on.as_slice() {
        [id] => device(id),
        _ => None,
    }
}

/// `runner up` brought a runner up for `id` on `port`.
pub(crate) fn runner_up(id: &str, port: u16) -> crate::outcome::Outcome {
    let recorded = row(Some(id), None).map(|r| r.map(|(_, port, _)| port));
    let (after, verified) = serving(port, recorded, smix_capsule::runner::health_ok);
    changes::RUNNER_UP
        .done(device(id), verified)
        .after_read(after.as_ref())
}

/// The runner `runner cycle` is about to restart on `port`, `id`'s when
/// one was named: the process its row names, read before the cycle.
pub(crate) struct Cycle {
    id: Option<String>,
    port: u16,
    was: Result<Option<ProcIdentity>, String>,
}

impl Cycle {
    pub(crate) fn before(id: Option<&str>, port: u16) -> Self {
        Self {
            id: id.map(str::to_string),
            port,
            was: row(id, Some(port)).map(|r| r.map(|(_, _, proc)| proc)),
        }
    }

    /// `runner cycle` restarted it.
    pub(crate) fn done(self) {
        let recorded = row(self.id.as_deref(), Some(self.port));
        let on = match (&recorded, &self.id) {
            (_, Some(id)) => device(id),
            (Ok(Some((id, _, _))), None) => device(id),
            (Ok(None) | Err(_), None) => None,
        };
        let before = match &self.was {
            Ok(Some(was)) => Some(fields!({ "pid": was.pid, "startedAt": was.started_at })),
            Ok(None) | Err(_) => None,
        };
        let now = recorded.map(|r| r.map(|(_, port, proc)| (port, proc)));
        let (after, verified) = cycled(self.port, self.was, now, smix_capsule::runner::health_ok);
        let result = changes::RUNNER_CYCLE.done(on, verified);
        let result = match before {
            Some(before) => result.before(&before),
            None => result,
        };
        result.after_read(after.as_ref()).print();
    }
}

/// The runner `runner down` is about to stop: its device when one was
/// named or the ledger names one, and the port it answers on.
pub(crate) struct Runner {
    pub(crate) id: Option<String>,
    pub(crate) port: Option<u16>,
    /// Whether the command line named the device.
    named: bool,
    /// Why the ledger could not say what was recorded before the stop.
    unread: Option<String>,
}

impl Runner {
    /// Read before the stop, since the stop deletes the row that says it.
    pub(crate) fn before(id: Option<&str>, port: Option<u16>) -> Self {
        let (recorded, unread) = match row(id, port) {
            Ok(recorded) => (recorded, None),
            Err(e) => (None, Some(e)),
        };
        Self {
            id: id
                .map(str::to_string)
                .or_else(|| recorded.as_ref().map(|(id, _, _)| id.clone())),
            port: port.or(recorded.map(|(_, port, _)| port)),
            named: id.is_some(),
            unread,
        }
    }

    /// What the ledger and the host's port say after the stop.
    pub(super) fn host_side(&self) -> (Option<Object>, Verified) {
        let by = if self.named { self.id.as_deref() } else { None };
        let recorded = row(by, self.port).map(|r| r.map(|(_, port, _)| port));
        let (after, verified) = stopped(self.port, recorded, smix_capsule::runner::read_health);
        (after, known_before(self.unread.as_deref(), verified))
    }

    /// `runner down` stopped the Android runner on `serial`.
    pub(crate) async fn stopped_on_android(self, serial: &str) {
        // the process ends a moment after the force-stop has returned
        let look = || smix_capsule::runner_android::runner_running(serial);
        let running = looked::until(look, |running| !*running).await;
        let (after, verified) = stopped_on_android(serial, self.host_side(), running);
        changes::RUNNER_DOWN
            .done(device(serial), verified)
            .after_read(after.as_ref())
            .print();
    }
}

/// A stop is not read back when the ledger could not say, before it, what
/// there was to look for afterwards.
fn known_before(unread: Option<&str>, verified: Verified) -> Verified {
    match (verified, unread) {
        (Verified::Yes(_), Some(e)) => Verified::No(format!(
            "the ledger could not be read before the runner was stopped, so the port it \
             recorded was never asked: {e}"
        )),
        (verified, Some(_) | None) => verified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn why(verified: &Verified) -> &str {
        match verified {
            Verified::No(why) => why,
            Verified::Yes(_) => panic!("verified"),
        }
    }

    fn read(after: Option<Object>) -> serde_json::Value {
        serde_json::Value::Object(after.expect("something was read"))
    }

    fn process(pid: u32, started_at: &str) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: started_at.into(),
            cmd: "xcodebuild test-without-building".into(),
        }
    }

    #[test]
    fn a_runner_is_up_when_its_row_names_the_port_and_the_port_answers() {
        let (after, verified) = serving(22087, Ok(Some(22087)), |_| true);
        assert_eq!(verified, Verified::read_in_a_test());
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
    fn a_cycle_is_read_back_only_by_a_row_that_names_another_process() {
        let before = || Ok(Some(process(41, "Thu Aug  6 10:00:00 2026")));
        let after = |pid, at: &str| Ok(Some((22087, process(pid, at))));

        let (read_after, verified) = cycled(
            22087,
            before(),
            after(57, "Thu Aug  6 10:05:00 2026"),
            |_| true,
        );
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(read_after),
            json!({
                "port": 22087, "recorded": true, "answers": true,
                "pid": 57, "startedAt": "Thu Aug  6 10:05:00 2026"
            })
        );
        // a pid handed out again to a process started later is another process
        let reused = cycled(
            22087,
            before(),
            after(41, "Thu Aug  6 10:05:00 2026"),
            |_| true,
        );
        assert_eq!(reused.1, Verified::read_in_a_test());

        let same = cycled(
            22087,
            before(),
            after(41, "Thu Aug  6 10:00:00 2026"),
            |_| true,
        );
        let said = why(&same.1);
        assert!(said.contains("the same runner process"), "{said}");
        assert!(said.contains("pid 41"), "{said}");

        let silent = cycled(
            22087,
            before(),
            after(57, "Thu Aug  6 10:05:00 2026"),
            |_| false,
        );
        assert!(why(&silent.1).contains("nothing answered /health on port 22087"));
        let unread = cycled(
            22087,
            Err("EIO".into()),
            after(57, "Thu Aug  6 10:05:00 2026"),
            |_| true,
        );
        assert!(why(&unread.1).contains("before the cycle"));
        assert!(why(&unread.1).contains("EIO"));
        let gone = cycled(22087, before(), Ok(None), |_| true);
        assert!(why(&gone.1).contains("records no runner"));
        assert!(read(gone.0)["pid"].is_null());
    }

    #[test]
    fn a_runner_is_down_when_its_row_is_gone_and_its_port_refuses() {
        let (after, verified) = stopped(Some(22087), Ok(None), |_| HealthRead::Refused);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "port": 22087, "recorded": false, "answers": false })
        );

        let (_, verified) = stopped(Some(22087), Ok(Some(22087)), |_| HealthRead::Refused);
        assert!(why(&verified).contains("still records a runner on port 22087"));

        let (after, verified) = stopped(Some(22087), Ok(None), |_| HealthRead::Answers);
        assert!(why(&verified).contains("still answers /health on port 22087"));
        assert_eq!(read(after)["answers"], true);

        // an Android runner with no row before: no port to ask
        let (after, verified) = stopped(None, Ok(None), |_| panic!("no port to ask"));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "port": null, "recorded": false, "answers": null })
        );

        let (_, verified) = stopped(Some(22087), Err("EIO".into()), |_| HealthRead::Refused);
        assert!(why(&verified).contains("EIO"));
    }

    #[test]
    fn a_port_that_did_not_refuse_and_did_not_answer_is_not_a_closed_one() {
        let silent = |_| HealthRead::Inconclusive("no status line within 2s".into());
        let (after, verified) = stopped(Some(22087), Ok(None), silent);
        let said = why(&verified);
        assert!(
            said.contains("port 22087 could not be told") && said.contains("no status line"),
            "{said}"
        );
        assert!(read(after)["answers"].is_null());
    }

    #[test]
    fn an_android_runner_is_down_when_the_device_has_no_process_of_it() {
        let host = || stopped(Some(22093), Ok(None), |_| HealthRead::Refused);
        let (after, verified) = stopped_on_android("emulator-5998", host(), Ok(false));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            read(after),
            json!({ "port": 22093, "recorded": false, "answers": false, "running": false })
        );

        let (after, verified) = stopped_on_android("emulator-5998", host(), Ok(true));
        assert!(why(&verified).contains("still running on emulator-5998"));
        assert_eq!(read(after)["running"], true);

        let (after, verified) =
            stopped_on_android("emulator-5998", host(), Err("device offline".into()));
        assert!(why(&verified).contains("device offline"));
        assert!(read(after)["running"].is_null());

        // what the host's side found wrong is said first
        let row_left = stopped(Some(22093), Ok(Some(22093)), |_| HealthRead::Refused);
        let (_, verified) = stopped_on_android("emulator-5998", row_left, Ok(true));
        assert!(why(&verified).contains("still records a runner"));
    }

    #[test]
    fn a_stop_is_not_read_back_when_the_ledger_was_unreadable_before_it() {
        assert_eq!(
            known_before(None, Verified::read_in_a_test()),
            Verified::read_in_a_test()
        );
        let unread = known_before(Some("not JSON"), Verified::read_in_a_test());
        assert!(why(&unread).contains("before the runner was stopped"));
        assert!(why(&unread).contains("not JSON"));
        let other = known_before(Some("not JSON"), Verified::No("the row is there".into()));
        assert_eq!(why(&other), "the row is there");
    }

    /// Every answer the port gives, with every ledger row read before and
    /// after, on the host alone and with each thing the device said.
    #[test]
    fn every_stop_ends_in_a_result_whatever_the_ledger_and_the_port_said() {
        use crate::outcome::held::{devices, held};
        let healths = || {
            let all = [
                HealthRead::Answers,
                HealthRead::Refused,
                HealthRead::Inconclusive("no status line within 2s".into()),
            ];
            for heard in &all {
                match heard {
                    HealthRead::Answers | HealthRead::Refused | HealthRead::Inconclusive(_) => {}
                }
            }
            all
        };
        let recorded = || [Ok(None), Ok(Some(22087)), Err("EIO".to_string())];
        let on_device = [
            None,
            Some(Ok(true)),
            Some(Ok(false)),
            Some(Err("adb: offline".into())),
        ];
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for port in [Some(22087), None] {
                for row in recorded() {
                    for heard in healths() {
                        for unread_before in [None, Some("not JSON")] {
                            for running in &on_device {
                                let host = stopped(port, row.clone(), |_| heard.clone());
                                let host = (host.0, known_before(unread_before, host.1));
                                let (after, verified) = match running {
                                    None => host,
                                    Some(running) => stopped_on_android("S", host, running.clone()),
                                };
                                let yes = matches!(verified, Verified::Yes(_));
                                let at = format!(
                                    "{device:?} {port:?} {row:?} {heard:?} {unread_before:?} {running:?}"
                                );
                                let device = device.clone();
                                held("runner down", yes, &at, || {
                                    changes::RUNNER_DOWN
                                        .done(Some(device), verified)
                                        .after_read(after.as_ref())
                                });
                                built += 1;
                                as_asked += usize::from(yes);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(built, 4 * 2 * 3 * 3 * 2 * 4);
        assert!(as_asked > 0, "no stop was read as asked");
    }
}

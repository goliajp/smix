//! The runner a supervisor watches, and what it does when that one stops
//! answering.

use super::{
    AskedBy, AttemptError, BringUpAttempter, CycleError, CycleTrigger, Cycled,
    HEALTH_FAILURE_LIMIT, RealBringUp, RunnerState, SuperviseError, Supervisor, UpError,
    collect_log_context, cycle_recorded, machine_leases, print_cycled_event, probe_health,
    recorded_on,
};
use crate::left::Left;
use crate::runner_android::UpOptions as AndroidUpOptions;
use crate::runner_rows::{
    Beside, OnPort, any_live_on_port_except, live_on_port_except, pid_and_start,
    record_this_supervisor, same_process,
};
use crate::runner_state::{Lookup, RecordedRunner, find_android, find_recorded};
use crate::runner_stop::stop_guarded;
use smix_lease::ProcIdentity;
use smix_lease::store::LeaseDir;
use std::path::{Path, PathBuf};

/// Host-side XCTest supervisor.
///
/// Tails the runner log at `.smix/runner/runner-<UDID>.log` and looks
/// for interrupt patterns (`** TEST INTERRUPTED **`,
/// `SchemeActionResultOperation started unexpectedly`). On match:
/// invokes [`cycle`](super::cycle) to tear the runner down and bring it
/// back up on the same device/port/bundle. Session persistence preserves
/// the client's `Session-Id` across the cycle. When that starts another
/// runner, this process goes on with it as its one recorded supervisor.
///
/// Backoff: at most one cycle per 60 s (a spurious hit during boot is
/// common). If 5 cycles fire inside 10 minutes the supervisor exits
/// non-zero so a monitoring layer can escalate.
///
/// An Android runner is watched by its `/health` alone: no log of it names
/// an interrupt. It is restarted by stopping it and bringing it up again,
/// with the app it was brought up for in front as that is.
///
/// Runs foreground; SIGINT / SIGTERM to the supervisor cleanly shuts
/// it down. `smix runner down` invoked separately still tears the
/// runner itself down.
pub fn supervise(
    root: &Path,
    port: u16,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    watch(root, Lookup::Port(port), None, runner_project)
}

/// [`supervise`] for the runner `udid`'s own ledger records, which has to be
/// on `port` when one is given. Ends, having asked the port nothing, once
/// that ledger records no runner, another process or another port, or once
/// another device whose runner would take the port is recorded on this one. The device may be an Android
/// one.
pub fn supervise_device(
    root: &Path,
    udid: &str,
    port: Option<u16>,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    watch(root, Lookup::Device(udid), port, runner_project)
}

fn watch(
    root: &Path,
    by: Lookup<'_>,
    expected: Option<u16>,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    let leases = machine_leases().map_err(SuperviseError::NoLedgers)?;
    let (runner, watches) = attach(&leases, by, expected)?;
    let position = match &watches {
        Watches::Xcodebuild(log) => std::fs::metadata(log).map(|m| m.len()).unwrap_or(0),
        Watches::Instrumentation(_) => 0,
    };
    let mut state = Supervisor {
        position,
        ..Default::default()
    };
    let mut watched = Watched {
        leases: &leases,
        root,
        runner_project,
        device: match by {
            Lookup::Device(udid) => Some(udid),
            Lookup::Port(_) => None,
        },
        port: runner.state.port,
        launcher: runner.proc,
        phone: smix_target::Phone::known(&runner.state.udid).map(smix_target::Phone::guarded),
        watches,
    };
    smix_lease::reach::behind(watched.port, &runner.state.udid);
    watched.may_reach()?;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        watched.poll(&mut state, &mut RealBringUp)?;
    }
}

/// Restarts an Android runner: [`crate::runner_android::cycle`], or a
/// stand-in for it.
type RestartAndroid =
    fn(&Path, &str, u16, Option<&ProcIdentity>, &AndroidUpOptions) -> Result<(), CycleError>;

/// What a supervisor has of its runner beside the port, by how it runs.
enum Watches {
    /// xcodebuild, and the log that says when it was interrupted.
    Xcodebuild(PathBuf),
    /// An instrumentation on an Android device, and what restarts it.
    Instrumentation(RestartAndroid),
}

fn attach(
    leases: &LeaseDir,
    by: Lookup<'_>,
    expected: Option<u16>,
) -> Result<(RecordedRunner, Watches), SuperviseError> {
    let unread = |e: crate::runner_state::LookupError| SuperviseError::RunnerUnread(e.to_string());
    let (runner, android) = match (find_recorded(leases, by).map_err(unread)?, by) {
        (Some(runner), _) => (runner, false),
        (None, Lookup::Port(port)) => return Err(SuperviseError::NotRecorded(port)),
        (None, Lookup::Device(id)) => match find_android(leases, id).map_err(unread)? {
            Some(runner) => (runner, true),
            None => return Err(SuperviseError::DeviceNotRecorded(id.to_string())),
        },
    };
    let st = &runner.state;
    if let Some(watched) = expected.filter(|port| *port != st.port) {
        return Err(moved(st, watched));
    }
    let attached = format!(
        "smix runner supervise: attached\n  udid={} port={}",
        st.udid, st.port
    );
    if android {
        println!("{attached}");
        return Ok((
            runner,
            Watches::Instrumentation(crate::runner_android::cycle),
        ));
    }
    let log = crate::runner_log::runner_output(st).map_err(SuperviseError::NoLog)?;
    println!("{attached} log={}", log.display());
    Ok((runner, Watches::Xcodebuild(log)))
}

fn moved(st: &RunnerState, watched: u16) -> SuperviseError {
    SuperviseError::MovedPort {
        udid: st.udid.clone(),
        watched,
        recorded: st.port,
    }
}

fn replaced(udid: &str, watched: &ProcIdentity, recorded: &ProcIdentity) -> SuperviseError {
    SuperviseError::Replaced {
        udid: udid.to_string(),
        watched: pid_and_start(watched),
        recorded: pid_and_start(recorded),
    }
}

/// Stop the runner this supervisor started on `udid`, which no row names:
/// no `runner down` would find it. One that has ended already is nothing.
fn end_unrecorded(udid: &str, own: &ProcIdentity) {
    let which = pid_and_start(own);
    match stop_guarded(own, std::time::Duration::from_secs(30), &|| Ok(())) {
        Ok(None) => {}
        Ok(Some(_)) => println!(
            "supervise: stopped the runner this supervisor started on {udid} ({which}), which \
             is no longer the recorded one"
        ),
        Err(why) => eprintln!(
            "supervise: the runner this supervisor started on {udid} ({which}) is no longer \
             the recorded one and could not be stopped: {why}"
        ),
    }
}

/// The runner a supervisor attached to.
struct Watched<'a> {
    leases: &'a LeaseDir,
    root: &'a Path,
    runner_project: Option<&'a Path>,
    /// The device it was started for; `None` when only a port was named.
    device: Option<&'a str>,
    port: u16,
    /// The process its row named when this began, or after its own hard restart.
    launcher: ProcIdentity,
    watches: Watches,
    /// The device, when it is a phone.
    phone: Option<smix_target::Phone>,
}

impl Watched<'_> {
    /// Whether the phone is registered still: one that is not is neither
    /// probed nor given another runner.
    fn may_reach(&self) -> Result<(), SuperviseError> {
        let Some(phone) = &self.phone else {
            return Ok(());
        };
        phone
            .still_registered()
            .map_err(|why| SuperviseError::Unregistered {
                udid: phone.id().to_string(),
                port: self.port,
                why,
            })
    }

    /// One turn of the loop: the port when it is due, then the log.
    fn poll(
        &mut self,
        state: &mut Supervisor,
        attempter: &mut dyn BringUpAttempter,
    ) -> Result<(), SuperviseError> {
        if state.probe_due() && state.health_trigger(self.answers()?) {
            let now = std::time::Instant::now();
            if state.may_cycle(now, &CycleTrigger::Health)? {
                let reason = format!("health-unreachable x{HEALTH_FAILURE_LIMIT}");
                self.cycle(&reason, &[], attempter)?;
                state.cycled(now);
            }
        }
        let Watches::Xcodebuild(log) = &self.watches else {
            return Ok(());
        };
        let log = log.clone();
        for marker in state.markers(&log) {
            let now = std::time::Instant::now();
            let hit = CycleTrigger::XcodebuildLog {
                line: marker.clone(),
            };
            if state.may_cycle(now, &hit)? {
                let context = collect_log_context(&log, &marker, 5);
                self.cycle(&marker, &context, attempter)?;
                state.cycled(now);
                break;
            }
        }
        Ok(())
    }

    fn answers(&self) -> Result<bool, SuperviseError> {
        self.may_reach()?;
        if let Some(udid) = self.device {
            self.own_runner(udid)?;
        }
        Ok(probe_health(self.port))
    }

    fn cycle(
        &mut self,
        reason: &str,
        context: &[String],
        attempter: &mut dyn BringUpAttempter,
    ) -> Result<(), SuperviseError> {
        self.may_reach()?;
        let own = self.device.map(|udid| self.own_runner(udid)).transpose()?;
        // a cycle is refused over an unread ledger too, and then none is told
        if let Some(RecordedRunner { state: st, .. }) = &own
            && let Some(beside) = self.on_port_beside(&st.udid).first()
        {
            return Err(self.shared(&beside, &st.udid));
        }
        print_cycled_event(reason, context);
        let (leases, root, project) = (self.leases, self.root, self.runner_project);
        let runner = match own {
            Some(own) => own,
            None => recorded_on(leases, self.port).map_err(SuperviseError::Cycle)?,
        };
        let (udid, holder) = (runner.state.udid.clone(), runner.lease.holder.clone());
        if let Watches::Instrumentation(restart) = self.watches {
            let opts = AndroidUpOptions {
                timeout_secs: crate::runner::ANDROID_UP_TIMEOUT_SECS,
                force: false,
                // the same runner is brought back on the same port, for
                // whoever is driving it: as with an iOS one, a live holder
                // is not asked about
                take_over: true,
                app: runner.state.bundle,
                relaunch: false,
            };
            let was = Some(&self.launcher);
            restart(root, &udid, self.port, was, &opts).map_err(SuperviseError::Cycle)?;
            return self.go_on_with_the_new_android(&udid, &holder);
        }
        let asked_by = AskedBy::Supervisor;
        let cycled = cycle_recorded(attempter, leases, root, runner, project, None, asked_by)
            .map_err(SuperviseError::Cycle)?;
        // a runner that recovered in place is the one watched before; whoever
        // replaced it meanwhile is seen at the next look
        match cycled {
            Cycled::InPlace => Ok(()),
            Cycled::Restarted(started) => self.go_on_with_the_new(&udid, &holder, started.as_ref()),
        }
    }

    /// Watch the runner a hard restart started, as its recorded supervisor.
    /// One taken down again by then, or recorded over, is none to watch: this
    /// supervisor gets no row, and what it `started` is not left unrecorded.
    fn go_on_with_the_new(
        &mut self,
        udid: &str,
        holder: &ProcIdentity,
        started: Option<&ProcIdentity>,
    ) -> Result<(), SuperviseError> {
        let runner = match self.look_up(udid)? {
            Some(runner) if started.is_some_and(|own| same_process(own, &runner.proc)) => runner,
            other => {
                started
                    .into_iter()
                    .for_each(|own| end_unrecorded(udid, own));
                return Err(match other {
                    Some(now) => replaced(udid, started.unwrap_or(&self.launcher), &now.proc),
                    None => SuperviseError::DeviceNotRecorded(udid.to_string()),
                });
            }
        };
        let log = crate::runner_log::runner_output(&runner.state).map_err(SuperviseError::NoLog)?;
        record_this_supervisor(self.leases, udid, holder).map_err(|why| {
            SuperviseError::Cycle(CycleError::Left {
                error: Box::new(CycleError::Up(UpError::Attempt(AttemptError::Ledger(why)))),
                left: Left::RunnerUpAndRecorded {
                    udid: udid.to_string(),
                    port: runner.state.port,
                },
            })
        })?;
        self.watches = Watches::Xcodebuild(log);
        self.launcher = runner.proc;
        Ok(())
    }

    /// Watch the Android runner a restart brought up. The device's holder
    /// from before it is put back; no supervisor row is written, since a
    /// `runner down` there reads none: this one ends at its next look, which
    /// finds the runner's row gone.
    fn go_on_with_the_new_android(
        &mut self,
        udid: &str,
        holder: &ProcIdentity,
    ) -> Result<(), SuperviseError> {
        let runner = self.recorded(udid)?;
        crate::runner_rows::put_back(self.leases, udid, std::process::id(), holder).map_err(
            |why| {
                SuperviseError::RunnerUnread(format!(
                    "the runner on {udid} was restarted, and the device's holder before it, pid \
                     {}, could not be put back in the ledger ({why}), so this supervisor ends",
                    holder.pid
                ))
            },
        )?;
        self.launcher = runner.proc;
        Ok(())
    }

    fn look_up(&self, udid: &str) -> Result<Option<RecordedRunner>, SuperviseError> {
        let found = match self.watches {
            Watches::Xcodebuild(_) => find_recorded(self.leases, Lookup::Device(udid)),
            Watches::Instrumentation(_) => find_android(self.leases, udid),
        };
        found.map_err(|e| SuperviseError::RunnerUnread(e.to_string()))
    }

    fn recorded(&self, udid: &str) -> Result<RecordedRunner, SuperviseError> {
        self.look_up(udid)?
            .ok_or_else(|| SuperviseError::DeviceNotRecorded(udid.to_string()))
    }

    /// The runner `udid`'s ledger records now, as long as it is the one this
    /// supervisor watches and no other device's is on its port.
    fn own_runner(&self, udid: &str) -> Result<RecordedRunner, SuperviseError> {
        let port = self.port;
        let runner = self.recorded(udid)?;
        let proc = &runner.proc;
        if runner.state.port != port {
            return Err(moved(&runner.state, port));
        }
        if (proc.pid, &proc.started_at) != (self.launcher.pid, &self.launcher.started_at) {
            return Err(replaced(udid, &self.launcher, proc));
        }
        if let Some(other) = self.on_port_beside(udid).row() {
            return Err(self.shared(&Beside::Row(other.clone()), udid));
        }
        Ok(runner)
    }

    /// Whose runner else is recorded on the port this one is watched by.
    fn on_port_beside(&self, udid: &str) -> OnPort {
        match self.watches {
            Watches::Xcodebuild(_) => live_on_port_except(self.leases, self.port, udid),
            Watches::Instrumentation(_) => any_live_on_port_except(self.leases, self.port, udid),
        }
    }

    fn shared(&self, beside: &Beside, udid: &str) -> SuperviseError {
        SuperviseError::Cycle(CycleError::PortShared {
            port: self.port,
            message: beside.cycle_refusal(self.leases, self.port, udid),
        })
    }
}

#[cfg(test)]
mod restart_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::{Resource, store::add_resource};

    // red when the port checked before is not compared with the row attached to
    #[test]
    fn a_runner_that_moved_before_the_watch_began_is_not_attached_to() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let row = Resource::Runner {
            port: 22094,
            proc: ProcIdentity {
                pid: 1,
                started_at: "then".into(),
                cmd: "xcodebuild".into(),
            },
            bundle: None,
            log: None,
        };
        add_resource(&leases, "DEVICE-A", row).expect("record it");
        let e = attach(&leases, Lookup::Device("DEVICE-A"), Some(22095))
            .map(|_| ())
            .expect_err("it is on another port by now");
        assert!(
            matches!(
                &e,
                SuperviseError::MovedPort {
                    watched: 22095,
                    recorded: 22094,
                    ..
                }
            ),
            "{e}"
        );
    }
}

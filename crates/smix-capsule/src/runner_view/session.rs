//! Which `xcodebuild` test session drives the runner on a port.
//!
//! A teardown interrupts the process named here, so a session is named only
//! when everything read agrees it is this runner's. The only device fact a
//! session shows is its `-destination`, and one device may have a runner on
//! several ports: its start time and the device ledger say which of them a
//! session is not for.

use super::xcodebuild_args;

/// The `xcodebuild` test session driving a runner, as far as the process
/// table says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    /// Nothing here could name one, which is not "there is none": a runner
    /// whose session has exited keeps serving.
    NotFound,
    /// The session that drives the runner.
    Pid(u32),
    /// Sessions that may drive it, when nothing read here says which does,
    /// or that the only one does.
    Unclear(Unclear),
}

/// The sessions that may drive a runner, and why it cannot be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unclear {
    /// Each session that may.
    pub pids: Vec<u32>,
    /// What leaves it open.
    pub why: String,
}

impl std::fmt::Display for Unclear {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pids: Vec<_> = self.pids.iter().map(ToString::to_string).collect();
        let (noun, open) = match pids.len() {
            0 => {
                return write!(
                    f,
                    "{}; which session drives the runner was not read",
                    self.why
                );
            }
            1 => ("pid", "whether it"),
            _ => ("pids", "which of them"),
        };
        write!(
            f,
            "{} (session {noun} {}), so {open} drives the runner is not known",
            self.why,
            pids.join(", ")
        )
    }
}

/// A runner app holding a port.
#[derive(Clone)]
pub(super) struct Runner {
    pub(super) port: u16,
    pub(super) device_id: String,
    pub(super) app_pid: u32,
    /// Microseconds since the epoch, or why they were not read.
    pub(super) started: Result<i64, String>,
}

/// A process whose command line holds the words of a runner's session.
#[derive(Clone)]
pub(super) struct Candidate {
    pub(super) pid: u32,
    pub(super) parent: u32,
    pub(super) args: Vec<String>,
    /// Microseconds since the epoch.
    pub(super) started: i64,
    /// The same start, spelled as a ledger spells it.
    pub(super) started_at: String,
}

/// A runner the device's ledger records, by its session.
pub(super) struct Record {
    pub(super) port: u16,
    pub(super) pid: u32,
    pub(super) started_at: String,
}

impl Record {
    /// A pid alone may since have gone to another process.
    fn names(&self, c: &Candidate) -> bool {
        self.pid == c.pid && self.started_at == c.started_at
    }
}

/// What was read of this machine's processes.
#[derive(Default)]
pub(super) struct Processes {
    pub(super) runners: Vec<Runner>,
    pub(super) candidates: Vec<Candidate>,
    /// Processes that may be sessions and were not read, and why.
    pub(super) unread_candidates: Vec<(u32, String)>,
    /// Why a process holding a port was not read; it may be a runner.
    pub(super) unread_holders: Vec<String>,
}

impl Processes {
    /// The session of `runner`, one of `self.runners`. `records` is what the
    /// ledger of its device holds.
    ///
    /// A session started before the app it drives, so one that started after
    /// it is another runner's; so is one recorded for another port. One that
    /// is recorded for no port could also be that of another runner of the
    /// device, and is then not told apart.
    pub(super) fn session_of(
        &self,
        runner: &Runner,
        records: &Result<Vec<Record>, String>,
    ) -> Session {
        let mut sessions = self.naming(&runner.device_id);
        let mut doubts: Vec<String> = Vec::new();
        match &runner.started {
            Ok(app) => sessions.retain(|c| c.started <= *app),
            Err(why) => doubts.push(why.clone()),
        }
        match records {
            Ok(records) => {
                let recorded = |c: &Candidate, here: bool| {
                    records
                        .iter()
                        .any(|r| r.names(c) && (r.port == runner.port) == here)
                };
                sessions.retain(|c| !recorded(c, false));
                if doubts.is_empty()
                    && let Some(own) = sessions.iter().find(|c| recorded(c, true))
                {
                    return Session::Pid(own.pid);
                }
            }
            Err(why) => doubts.push(why.clone()),
        }
        if sessions.len() > 1 {
            doubts.push("more than one `xcodebuild` test session names its device".into());
        }
        doubts.extend(self.other_ports(runner, &sessions));
        doubts.extend(self.unread_holders.iter().cloned());
        doubts.extend(self.unread_candidates.iter().map(|(_, why)| why.clone()));

        let unread = self.unread_candidates.iter().map(|(pid, _)| *pid);
        let pids: Vec<u32> = sessions.iter().map(|c| c.pid).chain(unread).collect();
        match pids[..] {
            [] if doubts.is_empty() => Session::NotFound,
            [pid] if doubts.is_empty() => Session::Pid(pid),
            _ => Session::Unclear(Unclear {
                pids,
                why: doubts.join(", and "),
            }),
        }
    }

    /// The sessions that name `udid`. A process that forks keeps its
    /// arguments in the child until the child runs another program, so one
    /// whose parent is a session of the same device is that copy.
    fn naming(&self, udid: &str) -> Vec<&Candidate> {
        let drive: Vec<&Candidate> = self
            .candidates
            .iter()
            .filter(|c| xcodebuild_args::drives(&c.args, udid))
            .collect();
        drive
            .iter()
            .filter(|c| !drive.iter().any(|d| d.pid == c.parent))
            .copied()
            .collect()
    }

    /// What the device's runners on other ports leave open: one whose app
    /// started before every session left cannot be driven by any of them.
    fn other_ports(&self, runner: &Runner, sessions: &[&Candidate]) -> Option<String> {
        let mut ports: Vec<u16> = self
            .runners
            .iter()
            .filter(|r| r.port != runner.port && r.device_id == runner.device_id)
            .filter(|r| match &r.started {
                Ok(app) => sessions.iter().any(|c| c.started <= *app),
                Err(_) => !sessions.is_empty(),
            })
            .map(|r| r.port)
            .collect();
        ports.sort_unstable();
        ports.dedup();
        let ports: Vec<_> = ports.iter().map(ToString::to_string).collect();
        (!ports.is_empty()).then(|| {
            format!(
                "its device has another runner, on port {}, and no record says which runner \
                 a session is for",
                ports.join(" and ")
            )
        })
    }
}

#[cfg(test)]
mod tests;

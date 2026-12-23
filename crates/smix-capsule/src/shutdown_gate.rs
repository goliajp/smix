//! Whether a simulator may be shut down, asked of this machine's processes
//! once its lease has answered.
//!
//! The lease names whoever said they hold the device. An `xcodebuild` test
//! session started outside smix says nothing to it, and a shutdown under
//! that session ends its run, so the runner sockets leading to the
//! simulator are read too, on every port.

use crate::runner_view::{Listener, Session, Survey};

/// What this machine's runner sessions say of shutting a device down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolderVerdict {
    /// No session drives it, and everything that could say so was read.
    Proceed,
    /// A session drives it, or whether one does was not read.
    Refuse {
        /// Which sessions, on which port, or which tool did not run.
        why: String,
    },
}

/// The runners this invocation stopped, by port, session PID and start time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoppedByMe(Vec<(u16, u32, i64)>);

impl StoppedByMe {
    /// The runner on `port`, whose session was `session_pid`, was stopped
    /// by this invocation.
    pub(crate) fn record(&mut self, port: u16, session_pid: u32, started: i64) {
        self.0.push((port, session_pid, started));
    }

    fn covers(&self, l: &Listener, session_start: &impl Fn(u32) -> Option<i64>) -> bool {
        self.0.iter().any(|&(port, pid, started)| {
            l.port == port && l.session == Session::Pid(pid) && session_start(pid) == Some(started)
        })
    }
}

/// May `device` be shut down, as far as the runner sessions on this machine
/// say? Asked after its lease, which stays the first answer. An emulator's
/// answer is its lease alone, so no survey runs for one.
pub fn unrecorded_holder_gate(device: &str, stopped_by_me: &StoppedByMe) -> HolderVerdict {
    if smix_simctl::registry::is_emulator_serial(device) {
        return HolderVerdict::Proceed;
    }
    let (survey, starts) = crate::runner_view::survey_with_session_starts();
    holder_verdict(device, stopped_by_me, survey, |pid| {
        starts
            .iter()
            .find(|entry| entry.0 == pid)
            .map(|entry| entry.1)
    })
}

/// [`unrecorded_holder_gate`], with the survey of this machine handed in.
#[doc(hidden)]
pub fn unrecorded_holder_gate_with(
    device: &str,
    stopped_by_me: &StoppedByMe,
    survey: impl FnOnce() -> Survey,
) -> HolderVerdict {
    if smix_simctl::registry::is_emulator_serial(device) {
        return HolderVerdict::Proceed;
    }
    holder_verdict(device, stopped_by_me, survey(), |_| None)
}

pub(crate) fn holder_verdict(
    device: &str,
    stopped_by_me: &StoppedByMe,
    survey: Survey,
    session_start: impl Fn(u32) -> Option<i64>,
) -> HolderVerdict {
    let mut holders = Vec::new();
    let mut pids = Vec::new();
    for l in &survey.listeners {
        if !l.device_id.eq_ignore_ascii_case(device) || stopped_by_me.covers(l, &session_start) {
            continue;
        }
        match &l.session {
            Session::NotFound => {}
            Session::Pid(pid) => {
                holders.push(format!(
                    "the runner on port {} is driven by `xcodebuild` session pid {pid}",
                    l.port
                ));
                pids.push(*pid);
            }
            Session::Unclear(unclear) => {
                holders.push(format!("the runner on port {} has {unclear}", l.port));
                pids.extend(&unclear.pids);
            }
        }
    }
    if !holders.is_empty() {
        let pids: Vec<_> = pids.iter().map(ToString::to_string).collect();
        let mut why = format!(
            "{device} was left running: {}. Shutting it down could end a run.",
            holders.join("; ")
        );
        if !pids.is_empty() {
            why.push_str(&format!(
                "\nInspect the session before ending it yourself:\n  ps -o pid=,lstart=,command= -p {}",
                pids.join(",")
            ));
        }
        if !survey.not_asked.is_empty() {
            why.push('\n');
            why.push_str(&survey.not_asked.join("; "));
        }
        return HolderVerdict::Refuse { why };
    }
    if !survey.not_asked.is_empty() {
        return HolderVerdict::Refuse {
            why: format!(
                "{device} was left running: whether a runner session drives it was not read: {}",
                survey.not_asked.join("; ")
            ),
        };
    }
    HolderVerdict::Proceed
}

#[cfg(test)]
mod tests;

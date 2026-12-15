//! Runner sessions on a port the device ledger has no record of.

use super::*;
use crate::runner_view::{Session, Unclear};

/// The `xcodebuild` runner sessions driving the sim that holds
/// `port`, with no state handle of our own to go on.
///
/// This used to be `pkill -f "xcodebuild.*SmixRunner"`, which matches on
/// the process name and so reached every runner on the machine. `smix`
/// supports several at once — `--parallel` and federation both depend on
/// it — and a teardown pinned to one port killed a resident runner on
/// another, belonging to someone else.
///
/// A session that is not answering on this port is not found here, and
/// that is the trade: an unrecorded, wedged runner now has to be stopped
/// by hand rather than by a sweep that could not tell whose it was.
///
/// Beside them, the device they are on, and each tool the survey could not
/// run: a session it did not look for is not found either, and the port
/// still answering is then said with it.
pub(super) fn unrecorded_sessions_on(port: u16) -> PortSessions {
    // Reads the same survey `smix status` reads. It used to run
    // its own `lsof` and its own `pgrep`, which meant two answers to
    // "what counts as a smix runner process" — and two answers drift.
    // The machine root had six copies of its own question and three of
    // them did not consult XDG_DATA_HOME.
    let survey = crate::runner_view::survey();
    let here: Vec<_> = survey
        .listeners
        .into_iter()
        .filter(|l| l.port == port)
        .collect();
    PortSessions {
        device: here.first().map(|l| l.device_id.clone()),
        sessions: here.into_iter().map(|l| l.session).collect(),
        not_asked: survey.not_asked,
    }
}

/// The sessions on a port, the device holding it, and what was not asked.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PortSessions {
    pub(crate) sessions: Vec<Session>,
    /// The simulator whose runner app holds the port, when one does.
    pub(crate) device: Option<String>,
    pub(crate) not_asked: Vec<String>,
}

/// What to do about runner sessions the device ledger has no record of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unrecorded {
    /// Nothing is holding the port but us.
    None,
    /// Something is, and nobody said to take it down.
    Reported(Vec<u32>),
    /// Something is, and somebody said so.
    Taken(Vec<u32>),
    /// Which session drives the runner is not known: the consent is for the
    /// runner on this port, and these may drive another.
    Unclear(Unclear),
}

/// Decide what a teardown may do to a runner it did not start.
///
/// The ledger is the authority: what is not written down is not this
/// command's to end. `runner up` has said so since C6 — it refuses a
/// port held by a runner the ledger has no record of, rather than killing
/// blindly. `down` did the opposite, quietly, and that is the shape of
/// the 2026-07 incident where a sweep took out another session's runner.
///
/// The fix is not "never" — `up`'s refusal points at `runner down` as the
/// way out, and a guard that leaves someone with no path gets worked
/// around rather than obeyed. It is "not silently": the default reports,
/// and taking it down is something a person says out loud.
#[must_use]
pub fn decide_unrecorded(sessions: Vec<Session>, consented: bool) -> Unrecorded {
    let mut pids = Vec::new();
    for session in sessions {
        match session {
            Session::NotFound => {}
            Session::Pid(pid) => pids.push(pid),
            Session::Unclear(unclear) => return Unrecorded::Unclear(unclear),
        }
    }
    if pids.is_empty() {
        Unrecorded::None
    } else if consented {
        Unrecorded::Taken(pids)
    } else {
        Unrecorded::Reported(pids)
    }
}

/// What a teardown says when it will not end a runner it did not start.
///
/// Its own function so the wording can be asserted rather than grepped
/// for: the sentence *is* the deliverable here — a refusal that does not
/// say whose the process might be, or how to proceed, is how a guard
/// turns into an obstacle and then into something people route around.
#[must_use]
pub fn unrecorded_refusal(port: u16, pids: &[u32]) -> String {
    let list = listed(pids, ", ");
    format!(
        "port {port} is held by a runner the device ledger has no record of \
         (pid {list}), and it is still running.\n\
         It may belong to another session — check before ending it:\n  \
         ps -o lstart=,command= -p {list}\n\
         If it should go, say so:\n  \
         smix runner down --runner-port {port} --include-unrecorded"
    )
}

/// What a teardown says when it cannot tell which session is the runner's.
#[must_use]
pub fn unclear_refusal(port: u16, unclear: &Unclear) -> String {
    if unclear.pids.is_empty() {
        return format!("port {port}: {unclear}; no session was signalled");
    }
    format!(
        "port {port} is held by a runner the device ledger has no record of, and {unclear} \
         and none was signalled.\n\
         Look at each:\n  \
         ps -o pid=,lstart=,command= -p {}\n\
         `smix status` lists the runners of every port. If this one should go and you know \
         which session is its, end that by pid:\n  \
         kill -INT <pid>",
        listed(&unclear.pids, ",")
    )
}

fn listed(pids: &[u32], between: &str) -> String {
    let pids: Vec<_> = pids.iter().map(ToString::to_string).collect();
    pids.join(between)
}

/// The sessions a teardown decides about on `port`; `survey` reads them.
///
/// Where the ledger recorded the port's runner, its session is that record's,
/// stopped or gone by now, so no other process is taken for it: a test session
/// of the same device that began before the app would otherwise be.
pub(super) fn sessions_left(recorded: bool, survey: impl FnOnce() -> PortSessions) -> PortSessions {
    if recorded {
        PortSessions::default()
    } else {
        survey()
    }
}

/// What a teardown says of a port that still answers, `said`, with each
/// tool the survey of its sessions could not run, `not_asked`.
pub(super) fn still_serves(
    port: u16,
    recorded: bool,
    not_asked: &[String],
    said: String,
) -> String {
    if !recorded {
        return not_asked
            .iter()
            .fold(said, |said, why| format!("{said}; {why}"));
    }
    format!(
        "the session of the runner the device ledger recorded on port {port} is stopped or \
         gone, and its app still serves; no other process was taken for its session\n{said}"
    )
}

/// Signal the unrecorded sessions somebody said to end, and say whether
/// this teardown has signalled any, `acted` included. A refusal is about
/// `device`, the simulator behind the port.
///
/// A refusal stays a refusal after something was ended or tried, since
/// whoever reads it stops the rest of their plan on it (the shutdown above
/// all); the earlier `problems` go before it in its text.
#[doc(hidden)]
pub fn end_unrecorded(
    port: u16,
    device: Option<&str>,
    decided: Unrecorded,
    mut acted: bool,
    problems: &mut Vec<String>,
    signal: &mut impl FnMut(u32, &str) -> Result<(), String>,
) -> Result<bool, DownError> {
    let left = match decided {
        Unrecorded::None => return Ok(acted),
        Unrecorded::Taken(pids) => {
            for pid in pids {
                println!("stopping unrecorded runner session on port {port}: pid={pid}");
                match signal(pid, "-INT") {
                    Ok(()) => acted = true,
                    Err(e) => problems.push(format!(
                        "unrecorded runner session on port {port} was not stopped: {e}"
                    )),
                }
            }
            return Ok(acted);
        }
        Unrecorded::Reported(pids) => unrecorded_refusal(port, &pids),
        Unrecorded::Unclear(unclear) => unclear_refusal(port, &unclear),
    };
    problems.push(left);
    Err(DownError::refused(device, problems.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT: u16 = 22095;
    const DEVICE: &str = "UNRECORDED-SESSION-DEVICE";

    fn on_port(sessions: Vec<Session>, not_asked: Vec<String>) -> PortSessions {
        PortSessions {
            sessions,
            device: Some(DEVICE.into()),
            not_asked,
        }
    }

    fn unclear() -> Session {
        Session::Unclear(Unclear {
            pids: vec![40, 50],
            why: "two sessions name its device".into(),
        })
    }

    type Sent = Vec<(u32, String)>;

    /// What a teardown does about these sessions, after one that `acted` and
    /// had these `problems`, and each pid it would have signalled; nothing
    /// is signalled here.
    fn ended_after(
        sessions: Vec<Session>,
        consented: bool,
        acted: bool,
        problems: &[&str],
    ) -> (Result<bool, DownError>, Sent) {
        let mut sent = Vec::new();
        let mut problems = problems.iter().map(|p| (*p).to_string()).collect();
        let decided = decide_unrecorded(sessions, consented);
        let acted = end_unrecorded(
            PORT,
            Some(DEVICE),
            decided,
            acted,
            &mut problems,
            &mut |pid, signal| {
                sent.push((pid, signal.to_string()));
                Ok(())
            },
        );
        (acted, sent)
    }

    fn ended(sessions: Vec<Session>) -> (Result<bool, DownError>, Sent) {
        ended_after(sessions, true, false, &[])
    }

    // red when the consent given for one runner ends whichever came first
    #[test]
    fn consent_signals_one_session_and_neither_of_two() {
        let (acted, sent) = ended(vec![Session::Pid(50)]);
        assert_eq!(acted, Ok(true));
        assert_eq!(sent, [(50, "-INT".to_string())]);

        let (refused, sent) = ended(vec![Session::Pid(30), unclear()]);
        assert_eq!(sent, [], "{refused:?}");
        let Err(DownError::Refused { device, why }) = refused else {
            panic!("two sessions were not refused: {refused:?}");
        };
        assert_eq!(device.as_deref(), Some(DEVICE));
        for said in [
            "port 22095 is held by a runner",
            "two sessions name its device (session pids 40, 50)",
            "none was signalled",
            "ps -o pid=,lstart=,command= -p 40,50",
            "kill -INT <pid>",
        ] {
            assert!(why.contains(said), "does not say `{said}`: {why}");
        }

        assert_eq!(ended(vec![Session::NotFound]), (Ok(false), Vec::new()));
    }

    // red when a refusal after a stop turns into a failure, which the plans
    // that read it go on past to the shutdown
    #[test]
    fn a_refusal_after_a_stop_keeps_what_went_before_and_stays_a_refusal() {
        let left = "the forward on 22095 was not stopped";
        for (session, consented, says) in [
            (Session::Pid(50), false, "--include-unrecorded"),
            (unclear(), true, "none was signalled"),
        ] {
            for (acted, problems) in [
                (true, &[left][..]),
                (false, &[left]),
                (true, &[]),
                (false, &[]),
            ] {
                let (said, sent) = ended_after(vec![session.clone()], consented, acted, problems);
                assert_eq!(sent, [], "{said:?}");
                let Err(DownError::Refused { why, .. }) = said else {
                    panic!("a refusal after acted={acted} is not a refusal: {said:?}");
                };
                assert!(why.contains(says), "{why}");
                assert_eq!(why.starts_with(left), !problems.is_empty(), "{why}");
            }
        }
    }

    // red when a port whose recorded runner's session died takes the
    // colleague's earlier build of the same device for that runner's session
    #[test]
    fn a_recorded_runner_whose_session_died_leaves_a_colleagues_earlier_build_alone() {
        // what the survey of the port says: the device's one test session,
        // begun before the app, is taken for the runner's
        let colleague = || on_port(vec![Session::Pid(4100)], Vec::new());
        for consented in [true, false] {
            let left = sessions_left(true, colleague);
            let (said, sent) = ended_after(left.sessions, consented, true, &[]);
            assert_eq!(
                (said, sent),
                (Ok(true), Vec::new()),
                "consented={consented}"
            );
        }
        assert_eq!(sessions_left(false, colleague), colleague());

        let answers = crate::runner::after_teardown::port_after_teardown(
            PORT,
            &crate::runner::HealthRead::Answers,
        )
        .expect_err("the app answers");
        let said = still_serves(PORT, true, &[], answers.clone());
        for says in [
            "the session of the runner the device ledger recorded on port 22095 is stopped or gone",
            "its app still serves",
            "no other process was taken for its session",
            answers.as_str(),
        ] {
            assert!(said.contains(says), "does not say `{says}`: {said}");
        }
        assert!(!said.contains("no record of"), "{said}");
        assert_eq!(still_serves(PORT, false, &[], answers.clone()), answers);
    }

    // red when a port that still answers is said without the `pgrep` that
    // did not run, which is why no session was found on it
    #[test]
    fn a_port_still_answering_names_the_pgrep_that_did_not_run() {
        let why = "`pgrep` could not be run (No such file or directory), so which session \
                   drives each runner was not read";
        let left = sessions_left(false, || on_port(Vec::new(), vec![why.to_string()]));
        assert_eq!(decide_unrecorded(left.sessions, true), Unrecorded::None);
        let said = still_serves(
            PORT,
            false,
            &left.not_asked,
            "port 22095 still answers".into(),
        );
        assert_eq!(said, format!("port 22095 still answers; {why}"));
    }
}

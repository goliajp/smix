//! What a cleanup could not close or put back: how many, and whose the
//! first one was. A failure built from several takes the cause of the
//! first that failed.

use smix_capsule::reconcile::CloseFailure;
use smix_error::Cause;

/// How many failed, and the party of the first (`None` inside when it
/// names none); nothing failed while `first` is `None`.
#[derive(Debug, Default)]
pub(crate) struct Failures {
    count: usize,
    first: Option<Option<Cause>>,
}

impl Failures {
    /// One more that failed, for `party`.
    pub(crate) fn add(&mut self, party: Option<Cause>) {
        self.count += 1;
        self.first.get_or_insert(party);
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// The party of the first that failed; `None` when nothing did.
    pub(crate) fn first(&self) -> Option<Option<Cause>> {
        self.first
    }

    /// These, then `later`'s: the first of these decides when there is one.
    pub(crate) fn then(self, later: Failures) -> Failures {
        Failures {
            count: self.count + later.count,
            first: self.first.or(later.first),
        }
    }
}

/// Whose failure a close reconcile attempted and did not finish is;
/// nothing when no party is named.
pub(crate) fn party_of(why: &CloseFailure) -> Option<Cause> {
    match why {
        // the process table, a signal, a process that outlived its signal,
        // a teardown of this machine's runner (as `runner down` judges its
        // own) or a ledger of this machine
        CloseFailure::ProcessUnread { .. }
        | CloseFailure::RecordingNotInterrupted { .. }
        | CloseFailure::RecordingIgnoredInterrupt { .. }
        | CloseFailure::RunnerLauncherUnread { .. }
        | CloseFailure::RunnerNotStopped { .. }
        | CloseFailure::SupervisorNotKilled { .. }
        | CloseFailure::ForwardNotSignalled { .. }
        | CloseFailure::ForwardIgnoredTerm { .. }
        | CloseFailure::NewerRow { .. }
        | CloseFailure::SettingsStillListed { .. }
        | CloseFailure::AndroidRunnerUnread { .. }
        | CloseFailure::AndroidRunnerNotStopped { .. } => Some(Cause::Host),
        CloseFailure::Shutdown { error, .. } => {
            crate::error::party(crate::error::simctl_cause(error))
        }
        // smix-adb and smix-target give these as sentences of several origins
        CloseFailure::SettingsNotRestored(_)
        | CloseFailure::ReverseNotRemoved(_)
        | CloseFailure::EmulatorNotStopped(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_failure_decides_and_every_one_is_counted() {
        let mut named = Failures::default();
        assert_eq!(named.first(), None);
        named.add(Some(Cause::Host));
        named.add(None);
        assert_eq!((named.count(), named.first()), (2, Some(Some(Cause::Host))));
        let mut unnamed = Failures::default();
        unnamed.add(None);
        unnamed.add(Some(Cause::Host));
        assert_eq!(unnamed.first(), Some(None));
        let both = unnamed.then(named);
        assert_eq!((both.count(), both.first()), (4, Some(None)));
        let later = Failures::default().then({
            let mut f = Failures::default();
            f.add(Some(Cause::Flow));
            f
        });
        assert_eq!((later.count(), later.first()), (1, Some(Some(Cause::Flow))));
    }

    /// Every close that did not happen, the sentence it printed as a
    /// `String`, and whose failure it is.
    fn closes() -> Vec<(CloseFailure, &'static str, Option<Cause>)> {
        use smix_lease::procinfo::ProcUnreadable;
        use smix_simctl::DeviceControlError as E;
        let unread = || ProcUnreadable("ps exited 1".into());
        vec![
            (
                CloseFailure::ProcessUnread {
                    pid: 7,
                    error: unread(),
                },
                "pid 7 could not be read, not signalled: ps exited 1",
                Some(Cause::Host),
            ),
            (
                CloseFailure::RecordingNotInterrupted {
                    pid: 7,
                    path: "/r.mp4".into(),
                    error: "no such process".into(),
                },
                "recording pid 7 could not be interrupted: no such process — /r.mp4 is still being written",
                Some(Cause::Host),
            ),
            (
                CloseFailure::RecordingIgnoredInterrupt {
                    pid: 7,
                    path: "/r.mp4".into(),
                },
                "recording pid 7 ignored SIGINT for 10s — /r.mp4 may be truncated; left running rather than hard-killed",
                Some(Cause::Host),
            ),
            (
                CloseFailure::RunnerLauncherUnread {
                    port: 22087,
                    error: unread(),
                },
                "runner on port 22087: launcher unreadable: ps exited 1",
                Some(Cause::Host),
            ),
            (
                CloseFailure::RunnerNotStopped {
                    port: 22087,
                    error: "still answers".into(),
                },
                "runner on port 22087 did not stop: still answers",
                Some(Cause::Host),
            ),
            (
                CloseFailure::SupervisorNotKilled {
                    pid: 7,
                    term: Some("denied".into()),
                    error: "denied".into(),
                },
                "supervisor pid 7 outlived SIGTERM (denied) and SIGKILL could not be sent: denied",
                Some(Cause::Host),
            ),
            (
                CloseFailure::ForwardNotSignalled {
                    local_port: 9,
                    error: "denied".into(),
                },
                "port forward on 9 could not be stopped: denied",
                Some(Cause::Host),
            ),
            (
                CloseFailure::ForwardIgnoredTerm {
                    local_port: 9,
                    pid: 7,
                },
                "port forward on 9 (pid 7) ignored SIGTERM for 5s",
                Some(Cause::Host),
            ),
            (
                CloseFailure::Shutdown {
                    udid: "U-1".into(),
                    error: E::NonZeroExit {
                        subcommand: "shutdown".into(),
                        argv: vec!["xcrun".into()],
                        code: 1,
                        stderr: "refused".into(),
                        wall_ms: 1,
                    },
                },
                "simctl shutdown U-1 failed: refused",
                None,
            ),
            (
                CloseFailure::Shutdown {
                    udid: "U-1".into(),
                    error: E::Spawn(std::io::Error::from(std::io::ErrorKind::NotFound)),
                },
                "could not run simctl shutdown U-1: entity not found",
                Some(Cause::Host),
            ),
            (
                CloseFailure::NewerRow { kind: "k".into() },
                "a ledger row of kind `k` was written by a newer smix than this one; it cannot be closed from here, so this teardown is incomplete",
                Some(Cause::Host),
            ),
            (
                CloseFailure::SettingsStillListed {
                    device_id: "U-1".into(),
                    error: "not JSON".into(),
                },
                "U-1: settings put back, but the ledger still lists them: not JSON",
                Some(Cause::Host),
            ),
            (
                CloseFailure::SettingsNotRestored(vec!["a".into(), "b".into()]),
                "a; b",
                None,
            ),
            (
                CloseFailure::ReverseNotRemoved("adb said no".into()),
                "adb said no",
                None,
            ),
            (
                CloseFailure::EmulatorNotStopped("still listed".into()),
                "still listed",
                None,
            ),
            (
                CloseFailure::AndroidRunnerUnread {
                    serial: "emulator-5554".into(),
                    port: 22093,
                    error: unread(),
                },
                "android runner on emulator-5554:22093: host-side process unreadable: ps exited 1",
                Some(Cause::Host),
            ),
            (
                CloseFailure::AndroidRunnerNotStopped {
                    serial: "emulator-5554".into(),
                    port: 22093,
                    error: "still forwarded".into(),
                },
                "android runner on emulator-5554:22093 did not stop: still forwarded",
                Some(Cause::Host),
            ),
        ]
    }

    #[test]
    fn a_close_that_did_not_happen_keeps_its_sentence_and_says_whose_it_is() {
        let mut judged = 0;
        for (why, said, party) in closes() {
            assert_eq!(why.to_string(), said);
            assert_eq!(party_of(&why), party, "{said}");
            judged += 1;
        }
        // every variant once, simctl's shutdown twice
        assert_eq!(judged, 17);
    }
}

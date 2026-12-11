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
            CloseFailure::AndroidRunnerUnread {
                serial: "emulator-5998".into(),
                port: 22093,
                error: unread(),
            },
            "android runner on emulator-5998:22093: host-side process unreadable: ps exited 1",
            Some(Cause::Host),
        ),
        (
            CloseFailure::AndroidRunnerNotStopped {
                serial: "emulator-5998".into(),
                port: 22093,
                error: "still forwarded".into(),
            },
            "android runner on emulator-5998:22093 did not stop: still forwarded",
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
    // every variant but the three that wrap another crate's error once,
    // simctl's shutdown twice; those three are in `wrapped_tests`
    assert_eq!(judged, 14);
}

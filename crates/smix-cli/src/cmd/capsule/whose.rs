//! Whose failure it is when a capsule command stops: read from the type of
//! what failed, never from the sentence.

use crate::CliError;
use crate::capsule::{CapsuleStateError, CapsuleUpError, CaptureError};
use crate::capsule_down::{CapsuleDownError, Step};
use crate::cmd::runner::whose_ios;
use crate::error::FailedStep;
use smix_capsule::bring_up::BringUpError;
use smix_error::Cause;

/// A capsule record of this machine could not be opened, read or written.
pub(crate) fn record(e: &CapsuleStateError) -> CliError {
    let said = e.to_string();
    match e {
        // this machine's directory, the store under the workspace, or a file
        // an earlier smix left there
        CapsuleStateError::NoMachineDir(_)
        | CapsuleStateError::File { .. }
        | CapsuleStateError::Open { .. }
        | CapsuleStateError::Record { .. }
        | CapsuleStateError::ReadLegacy { .. }
        | CapsuleStateError::DecodeLegacy { .. } => CliError::host(said),
    }
}

/// `capsule up` did not leave a capsule up.
pub(crate) fn not_up(e: CapsuleUpError) -> CliError {
    let said = e.to_string();
    match e {
        // a window is on this machine's screen and a hard capsule was asked for
        // and a record an older smix left, or a runner somebody else brought up,
        // is on this machine
        CapsuleUpError::Guard(_)
        | CapsuleUpError::SimulatorsUnread(_)
        | CapsuleUpError::RunnerUnread(_)
        | CapsuleUpError::RunnerNotACapsuleS { .. }
        | CapsuleUpError::RecordedByAnOlderSmix { .. } => CliError::host(said),
        CapsuleUpError::Record(unwritten) => record(&unwritten),
        // what the command leaves is said after it; the failure decides
        CapsuleUpError::Left { error, .. } | CapsuleUpError::Overtaken { error, .. } => {
            whose_ios::reworded(&not_up(*error), said)
        }
        // the bring-up's own failure decides; a rollback that failed is
        // said after it
        CapsuleUpError::Runner { error, capture, .. } => {
            // a simulator left booted is said in `said`; the failure under it decides
            let error = match *error {
                BringUpError::Left { error, .. } => *error,
                error => error,
            };
            let inner = match (error, capture) {
                (BringUpError::NotPrepared(why), Some(start)) => CliError::unjudged_unless(
                    "a typed reason from the capture server for the status it answered the capture start with",
                    crate::error::party(capture_cause(&start.error)),
                    why,
                ),
                (error, _) => whose_ios::not_brought_up(error, None),
            };
            whose_ios::reworded(&inner, said)
        }
    }
}

/// Whose failure a request to the capture server's is.
fn capture_cause(e: &CaptureError) -> Cause {
    match e {
        // the endpoint the caller gave in SMIX_CAPTURE_ENDPOINT is no
        // http address with a port
        CaptureError::Scheme(_) | CaptureError::Port(_) | CaptureError::NoAddress(_) => Cause::Flow,
        // nothing on this machine takes the connection
        CaptureError::Io { .. } => Cause::Host,
        // an answer smix's own reading of the status line does not parse,
        // as a tool's answer that does not parse is
        CaptureError::MalformedStatus(_) => Cause::Smix,
        // the server answered a failure and gave words for it; a step of
        // `capsule down` keeps this cause in the steps list
        CaptureError::Status { .. } => Cause::Unknown,
    }
}

fn step_cause(step: &Step) -> Cause {
    match step {
        // every failure of the iOS runner's teardown is a process, a
        // ledger or a port of this machine: nothing in it asks the device
        Step::Runner(_) | Step::Ledger(_) | Step::BootUnread(_) | Step::ShutdownRefused(_) => {
            Cause::Host
        }
        Step::Capture(e) => capture_cause(e),
        Step::Shutdown(e) => crate::error::simctl_cause(e),
    }
}

/// `capsule down` did not take the capsule down.
pub(crate) fn not_down(e: CapsuleDownError) -> CliError {
    let said = e.to_string();
    match &e {
        CapsuleDownError::Record(unread) => record(unread),
        // another run holds the device, whose it is did not read, or a
        // process nothing recorded holds the port
        CapsuleDownError::Refused(_) => CliError::host(said),
        // the steps run in order and the first that failed decides; every
        // step keeps its own cause and its own words in the steps list
        CapsuleDownError::Unfinished { first, later } => {
            let judged = CliError::unjudged_unless(
                "a typed reason from simctl for the shutdown it refused, or from the capture server for the status it answered",
                crate::error::party(step_cause(first)),
                said,
            );
            let steps: Vec<FailedStep> = std::iter::once(first)
                .chain(later)
                .map(|step| FailedStep {
                    step: step.name(),
                    cause: step_cause(step),
                    message: step.to_string(),
                })
                .collect();
            judged.with_steps(&steps)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_capsule::left::Left;

    fn status() -> Step {
        Step::Capture(CaptureError::Status {
            code: 500,
            body: "b".into(),
        })
    }

    /// `capsule down` that ended with these steps not finished, as it builds it.
    fn steps(failed: Vec<Step>) -> CapsuleDownError {
        crate::capsule_down::unfinished(failed).expect("a step did not finish")
    }

    /// What a request gets from a server whose status line does not parse.
    fn malformed() -> CaptureError {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!(
            "http://{}/capture/start",
            listener.local_addr().expect("an address")
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("the request");
            let mut asked = [0_u8; 512];
            let _ = stream.read(&mut asked);
            stream.write_all(b"hello\r\n\r\n").expect("the answer");
        });
        let error = crate::capsule::post_json(&url, "{}").expect_err("no status line");
        server.join().expect("the server answered");
        assert!(matches!(error, CaptureError::MalformedStatus(_)), "{error}");
        error
    }

    fn rows() -> Vec<(CapsuleDownError, Cause)> {
        let one = |step| steps(vec![step]);
        let no_port = "x".parse::<u16>().expect_err("no number");
        let closed = CaptureError::Io {
            operation: "connect 127.0.0.1:1".into(),
            source: std::io::Error::other("refused"),
        };
        let timed_out = smix_simctl::DeviceControlError::Timeout {
            subcommand: "simctl shutdown".into(),
            ms: 1,
        };
        vec![
            (CapsuleDownError::Refused("held".into()), Cause::Host),
            (
                one(Step::Runner("pid 7 is still running".into())),
                Cause::Host,
            ),
            (one(Step::Ledger("not JSON".into())), Cause::Host),
            (one(Step::BootUnread("no table".into())), Cause::Host),
            (
                one(Step::Capture(CaptureError::Scheme("ftp://a".into()))),
                Cause::Flow,
            ),
            (one(Step::Capture(CaptureError::Port(no_port))), Cause::Flow),
            (
                one(Step::Capture(CaptureError::NoAddress("a:1".into()))),
                Cause::Flow,
            ),
            (one(Step::Capture(closed)), Cause::Host),
            (one(Step::Capture(malformed())), Cause::Smix),
            (one(status()), Cause::Unknown),
            (one(Step::Shutdown(timed_out)), Cause::Host),
            // the first failed step decides; a later one that says nothing
            // typed does not take its cause away, and a later named one does
            // not give the first one a cause
            (
                steps(vec![Step::Runner("left".into()), status()]),
                Cause::Host,
            ),
            (
                steps(vec![status(), Step::Runner("left".into())]),
                Cause::Unknown,
            ),
            (
                steps(vec![
                    Step::Capture(CaptureError::Scheme("ftp://a".into())),
                    Step::Ledger("not JSON".into()),
                ]),
                Cause::Flow,
            ),
        ]
    }

    #[test]
    fn a_capsule_that_was_not_taken_down_says_whose_failure_it_is() {
        let mut read = 0;
        for (error, cause) in rows() {
            let said = error.to_string();
            let judged = not_down(error);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 14);
        let both = steps(vec![Step::Runner("left".into()), status()]);
        assert_eq!(
            both.to_string(),
            "capsule down did not finish, its record is kept: runner: left; capture: \
             status=500 body=b"
        );
    }

    fn started(error: CaptureError) -> Option<crate::capsule::CaptureStart> {
        Some(crate::capsule::CaptureStart {
            error,
            endpoint: "http://127.0.0.1:1".into(),
        })
    }

    #[test]
    fn a_capsule_that_did_not_come_up_says_whose_failure_it_is() {
        use smix_capsule::bring_up::BringUpError as B;
        let runner = |error, capture, rollback| CapsuleUpError::Runner {
            error: Box::new(error),
            capture,
            udid: "U".into(),
            rollback,
        };
        let not_prepared = || B::NotPrepared("capsule up: capture start failed".into());
        let rows = [
            (CapsuleUpError::Guard("a window".into()), Cause::Host),
            (
                CapsuleUpError::SimulatorsUnread(smix_simctl::DeviceControlError::ListExited {
                    subcommand: "list devices".into(),
                    code: Some(1),
                    stderr: "no answer".into(),
                }),
                Cause::Host,
            ),
            (
                runner(
                    not_prepared(),
                    started(CaptureError::Scheme("ftp://a".into())),
                    None,
                ),
                Cause::Flow,
            ),
            (
                runner(not_prepared(), started(malformed()), None),
                Cause::Smix,
            ),
            (
                runner(
                    not_prepared(),
                    started(CaptureError::Status {
                        code: 500,
                        body: "b".into(),
                    }),
                    None,
                ),
                Cause::Unknown,
            ),
            (
                runner(
                    B::NoRoom {
                        udid: "U".into(),
                        why: "full".into(),
                    },
                    None,
                    Some(CaptureError::Status {
                        code: 500,
                        body: "b".into(),
                    }),
                ),
                Cause::Host,
            ),
            (
                runner(B::Runner(smix_capsule::runner::UpError::NoApp), None, None),
                Cause::Flow,
            ),
            // what the command leaves does not change whose failure it is
            (
                runner(
                    B::Left {
                        error: Box::new(not_prepared()),
                        left: Left::SimulatorBooted { udid: "U".into() },
                    },
                    started(CaptureError::Scheme("ftp://a".into())),
                    None,
                ),
                Cause::Flow,
            ),
            (
                CapsuleUpError::Left {
                    error: Box::new(runner(
                        B::Runner(smix_capsule::runner::UpError::NoApp),
                        None,
                        None,
                    )),
                    left: Left::CaptureNotRolledBack { udid: "U".into() },
                },
                Cause::Flow,
            ),
            (
                CapsuleUpError::Left {
                    error: Box::new(CapsuleUpError::Guard("a window".into())),
                    left: Left::CapsuleUnrecorded {
                        udid: "U".into(),
                        port: 1,
                        capture: true,
                    },
                },
                Cause::Host,
            ),
        ];
        let mut read = 0;
        for (error, cause) in rows {
            let said = error.to_string();
            let judged = not_up(error);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 10);
        let rolled = runner(
            B::NoLedgers("none".into()),
            None,
            Some(CaptureError::Status {
                code: 500,
                body: "b".into(),
            }),
        );
        assert_eq!(
            rolled.to_string(),
            "none\ncapture rollback for U: status=500 body=b"
        );
    }

    #[test]
    fn a_record_that_does_not_open_is_the_host_s() {
        let root = tempfile::tempdir().expect("a directory");
        // a file where the store's directory would be
        std::fs::create_dir_all(root.path().join(".smix/kv")).expect("a store's place");
        std::fs::create_dir(root.path().join(".smix/store.lock")).expect("no lock file");
        let unopened = crate::capsule::store_record(root.path(), "made-up").expect_err("no store");
        assert!(
            matches!(unopened, CapsuleStateError::Open { .. }),
            "{unopened}"
        );
        let judged = record(&unopened);
        assert_eq!(judged.whose(), Cause::Host);
        assert_eq!(judged.to_string(), unopened.to_string());
    }
}

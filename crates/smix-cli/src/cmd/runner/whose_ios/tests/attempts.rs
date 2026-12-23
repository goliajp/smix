//! Every variant of one attempt at an iOS runner, built as smix-capsule
//! builds it, with whose failure it is.

use super::super::*;
use smix_capsule::left::Left;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;

pub(super) fn io() -> std::io::Error {
    std::io::Error::from(std::io::ErrorKind::PermissionDenied)
}

pub(super) fn exited() -> smix_simctl::DeviceControlError {
    smix_simctl::DeviceControlError::non_zero_exit("simctl launch", 1, "refused")
}

pub(super) fn timed_out() -> smix_simctl::DeviceControlError {
    smix_simctl::DeviceControlError::Timeout {
        subcommand: "simctl launch".into(),
        ms: 1,
    }
}

pub(super) fn attempts() -> Vec<(AttemptError, Cause)> {
    let status = std::process::ExitStatus::from_raw(256);
    vec![
        (
            AttemptError::Project(ProjectMissing::Named(PathBuf::from("made-up-p"))),
            Cause::Flow,
        ),
        (
            AttemptError::Project(ProjectMissing::Installed {
                last: PathBuf::from("made-up-r"),
                tried: vec![PathBuf::from("made-up-r")],
            }),
            Cause::Host,
        ),
        (AttemptError::RunnerDir(io()), Cause::Host),
        (
            AttemptError::Log {
                path: PathBuf::from("made-up-l"),
                error: io(),
            },
            Cause::Host,
        ),
        (AttemptError::LogHandle(io()), Cause::Host),
        (AttemptError::Spawn(io()), Cause::Host),
        (
            AttemptError::ExitedEarly {
                crash: Some("crashed".into()),
                status,
                log: "t".into(),
            },
            Cause::App,
        ),
        (
            AttemptError::ExitedEarly {
                crash: None,
                status,
                log: "t".into(),
            },
            Cause::Unknown,
        ),
        (
            AttemptError::DeviceNotReady {
                blocked: "Unlock".into(),
                timeout_secs: 1,
            },
            Cause::Device,
        ),
        (
            AttemptError::AutomationModeTimedOut {
                device: "U".into(),
                said: "Timed out while enabling automation mode.".into(),
                status,
                log: "t".into(),
            },
            Cause::Device,
        ),
        (
            AttemptError::NoCommonWire {
                ours: &[1],
                theirs: vec![9],
            },
            Cause::Host,
        ),
        (
            AttemptError::VersionMismatch {
                cli: "2",
                runner: "1".into(),
            },
            Cause::Host,
        ),
        (
            AttemptError::NotReaped {
                pid: 1,
                timeout_secs: 1,
                error: io(),
            },
            Cause::Host,
        ),
        (AttemptError::Ledger("l".into()), Cause::Host),
        (
            AttemptError::PortRecordedForAnother("p".into()),
            Cause::Host,
        ),
        (AttemptError::Stop("s".into()), Cause::Host),
        (AttemptError::Forwarder("f".into()), Cause::Host),
        (
            AttemptError::ForwarderAfter {
                attempt: Box::new(AttemptError::DeviceNotReady {
                    blocked: "Unlock".into(),
                    timeout_secs: 1,
                }),
                forwarder: Err("left".into()),
            },
            Cause::Device,
        ),
        (
            AttemptError::ForwarderAfter {
                attempt: Box::new(AttemptError::ExitedEarly {
                    crash: None,
                    status,
                    log: "t".into(),
                }),
                forwarder: Ok("stopped".into()),
            },
            Cause::Unknown,
        ),
        // what the attempt leaves does not change whose failure it is
        (
            AttemptError::Left {
                error: Box::new(AttemptError::Ledger("l".into())),
                left: Left::SupervisorUnrecorded {
                    udid: "U".into(),
                    port: 1,
                    sup_pid: 2,
                },
            },
            Cause::Host,
        ),
    ]
}

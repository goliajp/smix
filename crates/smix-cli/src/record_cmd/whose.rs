//! Whose failure a `record` command's error is, read from the error's type.

use crate::CliError;
use smix_capsule::reconcile::Outcome;
use smix_error::Cause;
use smix_lease::store::LeaseError;
use smix_sdk::leased::AdmissionError;
use std::path::PathBuf;

pub(crate) fn ledger_cause(e: &LeaseError) -> Cause {
    match e {
        // a ledger of this machine that cannot be read or written, or does
        // not parse, and a process table that does not answer
        LeaseError::Io { .. }
        | LeaseError::Malformed { .. }
        | LeaseError::MalformedRecord { .. }
        | LeaseError::Unverifiable { .. } => Cause::Host,
        // the device the caller named cannot be a ledger's name
        LeaseError::BadDeviceId { .. } => Cause::Flow,
    }
}

/// A ledger operation that failed.
pub(super) fn ledger(e: LeaseError) -> CliError {
    CliError::said(ledger_cause(&e), e.to_string())
}

/// A device this command was not given.
pub(super) fn not_admitted(e: AdmissionError) -> CliError {
    let cause = match &e {
        // another session of this machine holds it, or what the last one
        // left is still there or would not close
        AdmissionError::InUse { .. }
        | AdmissionError::HeldByRemains { .. }
        | AdmissionError::NotSettled { .. } => Cause::Host,
        AdmissionError::Ledger(e) => ledger_cause(e),
    };
    CliError::said(cause, e.to_string())
}

/// The closes that did not leave the device clean, as the failure of a
/// stop; `None` when every one did.
pub(super) fn not_stopped(udid: &str, path: &str, outcomes: &[Outcome]) -> Option<CliError> {
    let why: Vec<String> = outcomes
        .iter()
        .filter_map(|o| match o {
            Outcome::Closed(_) | Outcome::AlreadyGone(_) | Outcome::Skipped(_) => None,
            // the recorder is a process of this machine: it could not be
            // read, did not take the signal or did not end in its time;
            // a refusal is another session's run on the device
            Outcome::Failed(why) => Some(why.to_string()),
            Outcome::Refused(line) => Some(line.clone()),
        })
        .collect();
    if why.is_empty() {
        return None;
    }
    Some(CliError::host(format!(
        "{udid}: the recording to {path} was not stopped cleanly: {}",
        why.join("; ")
    )))
}

/// Why a stopped recording is not a movie.
#[derive(Debug)]
pub(super) enum NotPlayable {
    /// The file the ledger names cannot be opened.
    NotThere {
        path: PathBuf,
        source: std::io::Error,
    },
    /// It opened and could not be read.
    Unread(std::io::Error),
    /// It holds nothing.
    Empty { path: PathBuf },
    /// It has no `moov` box.
    Unfinished { path: PathBuf, len: u64 },
}

impl std::fmt::Display for NotPlayable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotPlayable::NotThere { path, source } => {
                write!(f, "the recording is not at {}: {source}", path.display())
            }
            NotPlayable::Unread(e) => write!(f, "{e}"),
            NotPlayable::Empty { path } => {
                write!(f, "{} is empty — nothing was recorded", path.display())
            }
            NotPlayable::Unfinished { path, len } => write!(
                f,
                "{} has no `moov` box ({len} bytes) — the recorder did not finish it, and players will not open it",
                path.display()
            ),
        }
    }
}

impl From<NotPlayable> for CliError {
    fn from(e: NotPlayable) -> Self {
        let cause = match &e {
            // a file of this machine's that is gone or does not read, and
            // a recorder that ended without writing its trailer
            NotPlayable::NotThere { .. }
            | NotPlayable::Unread(_)
            | NotPlayable::Unfinished { .. } => Cause::Host,
            // the recorder ran and ended cleanly and the device gave it no
            // frame: what a device that is not booted leaves
            NotPlayable::Empty { .. } => Cause::Device,
        };
        CliError::said(cause, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ledger_error_is_the_host_s_unless_the_device_s_name_cannot_be_one() {
        let io = LeaseError::Io {
            path: "p".into(),
            source: std::io::Error::other("no"),
        };
        let malformed = LeaseError::Malformed {
            path: "p".into(),
            detail: "d".into(),
        };
        let unverifiable = LeaseError::Unverifiable {
            pid: 1,
            why: "no table".into(),
        };
        let bad = LeaseError::BadDeviceId {
            device_id: "a/b".into(),
        };
        let said = bad.to_string();
        let judged = [io, malformed, unverifiable].map(|e| ledger(e).whose());
        assert_eq!(judged, [Cause::Host; 3]);
        let bad = ledger(bad);
        assert_eq!(bad.whose(), Cause::Flow);
        assert_eq!(bad.to_string(), said);
    }

    #[test]
    fn a_device_in_use_is_the_host_s_and_a_ledger_error_keeps_its_own_judgement() {
        let in_use = AdmissionError::InUse {
            device_id: "made-up".into(),
            holder_pid: 1,
            holder_cmd: "smix run".into(),
            acquired_at: "2026-08-06T10:00:00Z".into(),
            idle_secs: None,
        };
        let said = in_use.to_string();
        let in_use = not_admitted(in_use);
        assert_eq!(in_use.whose(), Cause::Host);
        assert_eq!(in_use.to_string(), said);
        let remains = AdmissionError::HeldByRemains {
            device_id: "made-up".into(),
            holder_cmd: "smix run".into(),
        };
        assert_eq!(not_admitted(remains).whose(), Cause::Host);
        let bad = AdmissionError::Ledger(LeaseError::BadDeviceId {
            device_id: "a/b".into(),
        });
        assert_eq!(not_admitted(bad).whose(), Cause::Flow);
    }

    #[test]
    fn a_refused_close_is_a_stop_that_failed_and_a_clean_one_is_not() {
        let clean = [Outcome::AlreadyGone("pid 1 already exited".into())];
        assert!(not_stopped("made-up", "a.mp4", &clean).is_none());
        let refused = [
            Outcome::Closed("closed".into()),
            Outcome::Refused("held by pid 4242".into()),
        ];
        let failed = not_stopped("made-up", "a.mp4", &refused).expect("a failure");
        assert_eq!(failed.whose(), Cause::Host);
        assert_eq!(
            failed.to_string(),
            "made-up: the recording to a.mp4 was not stopped cleanly: held by pid 4242"
        );
    }

    #[test]
    fn a_recording_that_does_not_read_is_the_host_s() {
        let unread = CliError::from(NotPlayable::Unread(std::io::Error::other("no")));
        assert_eq!(unread.whose(), Cause::Host);
        assert_eq!(unread.to_string(), "no");
    }
}

//! An instrumentation that was started and could not be recorded in the
//! device's ledger: why it was not, and what became of it.

use std::process::ExitStatus;

use smix_adb::NoAnswer;

use super::EndedBecause;

/// Why the device's ledger was not written.
#[derive(Debug)]
pub enum Unwritable {
    /// This machine has no place for device ledgers; the sentence.
    NoPlace(String),
    /// The ledger could not be read or written.
    Ledger(smix_lease::store::LeaseError),
}

impl std::fmt::Display for Unwritable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unwritable::NoPlace(said) => f.write_str(said),
            Unwritable::Ledger(e) => write!(f, "{e}"),
        }
    }
}

/// What became of a runner that could not be recorded: the host's
/// `am instrument` killed and collected, the package force-stopped on the
/// device.
#[derive(Debug)]
pub struct Abandoned {
    /// The host-side process.
    pub pid: u32,
    /// How it ended once killed, or why it could not be stopped.
    pub host: Result<ExitStatus, std::io::Error>,
    /// `am force-stop` on the device.
    pub device: Result<(), NoAnswer>,
}

impl std::fmt::Display for Abandoned {
    /// Said after why the runner was not recorded, of a runner that was
    /// running when it was stopped.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pid = self.pid;
        match &self.host {
            Ok(_) => write!(f, "; pid {pid} was stopped rather than left unrecorded")?,
            Err(e) => write!(f, "; and pid {pid} could not be stopped: {e}")?,
        }
        self.on_device(f)
    }
}

impl Abandoned {
    fn on_device(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.device {
            Ok(()) => Ok(()),
            Err(stop) => write!(f, "; and on the device: {stop}"),
        }
    }

    /// The sentence of an instrumentation that ended before it answered,
    /// with the one thing that differs: it ended before it was recorded.
    pub(super) fn exited(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        port: u16,
        because: &EndedBecause,
        tail: &str,
    ) -> std::fmt::Result {
        let how = match &self.host {
            Ok(status) => status.to_string(),
            Err(e) => format!("its status could not be collected: {e}"),
        };
        super::up_error::ended(f, &how, port, because, tail)?;
        f.write_str("\nIts process ended before it could be recorded in the device ledger")?;
        self.on_device(f)
    }
}

#[cfg(test)]
mod tests {
    use super::super::StartError;
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    fn stopped() -> Abandoned {
        Abandoned {
            pid: 4242,
            host: Ok(ExitStatus::from_raw(9)),
            device: Ok(()),
        }
    }

    #[test]
    fn a_runner_not_recorded_while_running_says_it_in_the_words_it_always_did() {
        let unread = StartError::Unreadable {
            error: smix_lease::procinfo::ProcUnreadable("ps: EIO".into()),
            abandoned: stopped(),
        };
        assert_eq!(
            unread.to_string(),
            "the runner could not be recorded in the device ledger: pid 4242 could not be \
             recorded in the ledger: ps: EIO; pid 4242 was stopped rather than left unrecorded"
        );
        let unwritable = StartError::Unwritable {
            error: Unwritable::NoPlace("no place".into()),
            abandoned: Abandoned {
                host: Err(std::io::Error::other("busy")),
                ..stopped()
            },
        };
        assert_eq!(
            unwritable.to_string(),
            "the runner could not be recorded in the device ledger: no place; and pid 4242 \
             could not be stopped: busy"
        );
    }
}

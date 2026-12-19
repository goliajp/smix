//! The sentences about a port another device is recorded on.

use super::{Beside, UnreadLedger};

impl UnreadLedger {
    fn subject(&self) -> String {
        match &self.device {
            Some(device) => format!("the ledger of {device} could not be read"),
            None => "the device ledgers could not be listed".into(),
        }
    }

    /// What a bring-up says before it goes on past it.
    #[must_use]
    pub fn passed_by_up(&self, port: u16) -> String {
        format!(
            "runner up: {} ({}), so whether it records a runner on port {port} is not known",
            self.subject(),
            self.why
        )
    }
}

impl Beside {
    /// Why a port was left unasked after a teardown.
    #[must_use]
    pub fn not_asked(&self, port: u16) -> String {
        match self {
            Beside::Row(row) => {
                let left = match &row.unasked {
                    None => format!("(pid {}), and", row.pid),
                    Some(why) => {
                        format!(
                            "(pid {}), whose process could not be asked: {why};",
                            row.pid
                        )
                    }
                };
                format!(
                    "port {port} was not asked — the ledger also records {}'s {} on it {left} \
                     that one was left as it is",
                    row.device, row.what
                )
            }
            Beside::Unread(ledger) => format!(
                "port {port} was not asked — {} ({}), so whether it holds that port is not known",
                ledger.subject(),
                ledger.why
            ),
        }
    }

    /// Why a port cannot say whether the runner that was stopped is gone.
    #[must_use]
    pub fn cannot_speak(&self, port: u16) -> String {
        match self {
            Beside::Row(row) => {
                let state = match &row.unasked {
                    None => "running".into(),
                    Some(why) => format!("which could not be asked: {why}"),
                };
                format!(
                    "the port could not speak for this runner: the ledger also records {}'s {} \
                     on port {port} (pid {}, {state}), so what answers there was not asked.",
                    row.device, row.what, row.pid
                )
            }
            Beside::Unread(ledger) => format!(
                "the port could not speak for this runner: {} ({}), so whether another runner \
                 holds port {port} is not known, and the port was not asked.",
                ledger.subject(),
                ledger.why
            ),
        }
    }
}

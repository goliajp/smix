//! The sentences about a port another device is recorded on.

use super::{Beside, OtherRow, RowKind, UnreadLedger, own_runner_runs};
use smix_lease::store::LeaseDir;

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

    /// Why the runner of `udid` a cycle stopped is not started again on `port`.
    pub(crate) fn not_started_again(&self, port: u16, udid: &str) -> String {
        format!(
            "{} it was not started again. `smix runner up --device {udid} --app <bundle-id> \
             --runner-port <port>` starts it on a free port",
            self.holds(port)
        )
    }

    /// The first half of a refusal: what else is on `port`, or may be.
    fn holds(&self, port: u16) -> String {
        match self {
            Beside::Row(row) => {
                let and = match &row.unasked {
                    None => ", so".to_string(),
                    Some(why) => format!(", whose process could not be asked: {why}; so"),
                };
                format!(
                    "port {port} is also recorded for {}'s {} (pid {}){and}",
                    row.device, row.what, row.pid
                )
            }
            Beside::Unread(ledger) => format!(
                "{} ({}), so whether it holds port {port} is not known, and",
                ledger.subject(),
                ledger.why
            ),
        }
    }

    /// The refusal of a cycle of `udid`'s runner on `port`.
    pub(crate) fn cycle_refusal(&self, leases: &LeaseDir, port: u16, udid: &str) -> String {
        let clause = self.holds(port);
        format!(
            "{clause} what answers there may not be {udid}'s runner — nothing was cycled. \
             `smix runner down --device {udid}` stops {udid}'s, and `smix runner up --device \
             {udid} --app <bundle-id> --runner-port <port>` starts it on a free port.{}",
            own_runner_left(leases, udid)
        )
    }

    /// What a cleanup adds to a runner it closed without asking its port.
    pub(crate) fn beside_a_close(&self) -> String {
        match self {
            Beside::Row(row) => {
                format!("{}'s {} is also recorded on it", row.device, row.what)
            }
            Beside::Unread(ledger) => format!("{} ({})", ledger.subject(), ledger.why),
        }
    }
}

impl OtherRow {
    /// Why an Android runner is not brought up on `port`, which adb would
    /// take from what is recorded there.
    pub(crate) fn forward_refusal(&self, port: u16, serial: &str) -> String {
        format!(
            "port {port} is recorded for {}'s {} (pid {}), and adb would take it from there: \
             nothing was forwarded to {serial}. Bring its runner up on a free port with \
             `--runner-port <port>`",
            self.device, self.what, self.pid
        )
    }

    /// The refusal of a bring-up of `udid` on `port`.
    #[must_use]
    pub fn up_refusal(&self, leases: &LeaseDir, port: u16, udid: &str) -> String {
        let state = match &self.unasked {
            None => "which is still running,".into(),
            Some(why) => format!("whose process could not be asked ({why}),"),
        };
        format!(
            "port {port} is recorded for {}'s {} (pid {}), {state} so a runner for {udid} was \
             not started there — no runner was built or started. {}{}",
            self.device,
            self.what,
            self.pid,
            self.another_port(),
            own_runner_left(leases, udid)
        )
    }

    /// The failure of a bring-up that found `self` after it had started its
    /// own `what`, pid `own`; `taken_back` says what became of that one when
    /// its process or its row stayed.
    pub(super) fn taken_while_starting(
        &self,
        port: u16,
        what: RowKind,
        udid: &str,
        own: u32,
        taken_back: Result<(), String>,
    ) -> String {
        let end = match taken_back {
            Ok(()) => {
                format!("The one for {udid} (pid {own}) was stopped again and its row taken back.")
            }
            Err(left) => format!("The one for {udid} (pid {own}) {left}."),
        };
        format!(
            "port {port} was recorded for {}'s {} (pid {}) while a {what} for {udid} was \
             starting there. {end} {}",
            self.device,
            self.what,
            self.pid,
            self.another_port()
        )
    }

    fn another_port(&self) -> String {
        format!(
            "Bring this one up on another port with --runner-port, or stop the other first with \
             `smix runner down --device {b}` (refused while another run holds {b}).",
            b = self.device
        )
    }
}

fn own_runner_left(leases: &LeaseDir, udid: &str) -> String {
    if own_runner_runs(leases, udid) {
        format!(" {udid}'s own runner was left as it is.")
    } else {
        String::new()
    }
}

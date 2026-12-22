//! The device lifecycle fence: devices are started, stopped and created
//! through smix, and anything else is refused or written down.
//!
//! Two halves. `smix guard lifecycle` judges a shell command before an
//! agent runs it (the plugin's hook pipes the command in). The runtime
//! half lives in `smix_capsule::device_fence` and refuses to drive a
//! device the ledger has no owner for, which also catches devices that a
//! script started where no hook could see.

pub(crate) mod plugin_freshness;
pub(crate) mod rules;
pub(crate) mod unanswered;

use std::io::{Read, Write};

// a refused step would end a run somebody else has, so it exits with the
// code of a held device. not 2: the hook shim maps this to the hook's own
// "block" status, and an older smix without this subcommand exits 2 from
// its argument parser
use crate::device_in_use::EXIT_CODE as REFUSED;

/// What `smix guard` judges.
#[derive(clap::Subcommand, Debug)]
pub(crate) enum GuardAction {
    /// Read a shell command on stdin; exit 7 when it starts, stops,
    /// erases or creates a device outside smix. The plugin's hook runs it.
    ///
    /// No --json: it speaks a hook's protocol, a command on stdin and an exit code.
    Lifecycle,
}

/// `smix doctor`'s fence checks, appended to `checks`: devices running
/// outside smix, and a plugin older than this binary. They mark a line and
/// leave doctor's exit status alone: scripts read doctor under `set -e`,
/// and a plugin that lags a release would fail every one of them.
pub(crate) async fn doctor_checks(checks: &mut Vec<crate::readiness::Check>) {
    use crate::readiness::{Check, Status};
    let (booted, simulators_unread) =
        unanswered::running_simulators(crate::host_view::booted().await);
    // adb's own line is all this needs; no device is asked its release
    let (emulators, unread) = unanswered::running_emulators(smix_adb::listing::devices());
    let outside = unanswered::unanswered(booted.iter().chain(&emulators).map(String::as_str));
    let unread: Vec<String> = simulators_unread.into_iter().chain(unread).collect();
    let (status, detail) = unanswered::verdict(&outside, &unread);
    checks.push(Check {
        id: "devices-outside-smix",
        status,
        detail,
    });
    let (status, detail) = match plugin_freshness::doctor_verdict() {
        Ok(detail) => (Status::Ok, detail),
        Err(detail) => (Status::Blocked, detail),
    };
    checks.push(Check {
        id: "plugin-current",
        status,
        detail,
    });
}

/// Refuse to run against `device` when it is a running simulator or
/// emulator that smix neither booted nor was told to take on. Devices
/// that are off or physical are left to the paths that handle them. A
/// simulator simctl did not list may be running, and is refused unless the
/// ledger answers for it either way.
pub(crate) async fn refuse_if_outside(device: Option<&str>) -> Result<(), crate::CliError> {
    use smix_capsule::device_fence::{Refused, check};
    use smix_simctl::registry::DeviceKind;
    let Some(id) = device else { return Ok(()) };
    match crate::device_kind_of(id) {
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => Ok(()),
        DeviceKind::Emulator => check(id).map_err(refused),
        DeviceKind::Simulator => match crate::host_view::booted().await {
            Ok(on) if on.contains(&id.to_uppercase()) => check(id).map_err(refused),
            Ok(_) => Ok(()),
            Err(e) => check(id).map_err(|why| match why {
                Refused::Unanswered { .. } => crate::CliError::host(format!(
                    "whether {id} is running, started outside smix, could not be read: simctl \
                     could not list the simulators ({e}). smix neither booted it nor was told to \
                     take it on, so it is not driven; run the command again once `xcrun simctl \
                     list devices` answers"
                )),
                Refused::NoLedgerHome(_) | Refused::LedgerUnread(_) => refused(why),
            }),
        },
    }
}

pub(crate) fn refused(why: smix_capsule::device_fence::Refused) -> crate::CliError {
    use smix_capsule::device_fence::Refused as R;
    let cause = match &why {
        R::NoLedgerHome(_) => smix_error::Cause::Host,
        R::LedgerUnread(e) => crate::record_cmd::whose::ledger_cause(e),
        // the caller named a running device that nobody registered with
        // smix, by booting or by claiming it
        R::Unanswered { .. } => smix_error::Cause::Flow,
    };
    crate::CliError::said(cause, why.to_string())
}

/// `smix guard lifecycle`: read the command text on stdin, refuse a
/// lifecycle step taken outside smix, log the excepted ones.
pub(crate) fn guard_lifecycle() -> Result<u8, crate::CliError> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| crate::CliError::host(format!("read the command on stdin: {e}")))?;
    match rules::judge(&text) {
        rules::Verdict::Allow => Ok(0),
        rules::Verdict::Excepted(rows) => {
            for (reason, command) in rows {
                log_exception("command", &command, &reason);
            }
            Ok(0)
        }
        rules::Verdict::Deny(why) => {
            eprintln!("smix fence: {why}");
            if let Some(stale) = plugin_freshness::hook_plugin_staleness() {
                eprintln!("smix fence: {stale}");
            }
            Ok(REFUSED)
        }
    }
}

/// Append one exception to the machine's log, so that going around the
/// fence always leaves a line somebody can read. A log that cannot be
/// written is said, and does not undo the exception.
pub(crate) fn log_exception(kind: &str, subject: &str, reason: &str) {
    let Some(root) = smix_lease::store::machine_root() else {
        eprintln!("warning: no machine directory; fence exception not logged");
        return;
    };
    let line = serde_json::json!({
        "at": smix_lease::store::now_rfc3339(),
        "kind": kind,
        "subject": subject,
        "reason": reason,
        "cwd": std::env::current_dir().ok(),
        "pid": std::process::id(),
    });
    let written = std::fs::create_dir_all(&root).and_then(|()| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("fence-exceptions.jsonl"))
            .and_then(|mut f| writeln!(f, "{line}"))
    });
    if let Err(e) = written {
        eprintln!("warning: fence exception not logged: {e}");
    }
}

#[cfg(test)]
mod tests {
    use smix_capsule::device_fence::Refused;
    use smix_error::Cause;

    /// A machine with no home for its ledgers, which no command line with
    /// an isolated machine directory reaches.
    #[test]
    fn a_fence_with_no_ledger_home_is_the_host_s() {
        let refused = super::refused(Refused::NoLedgerHome("no home".into()));
        assert_eq!(
            (refused.whose(), refused.to_string()),
            (Cause::Host, "no home".into())
        );
    }
}

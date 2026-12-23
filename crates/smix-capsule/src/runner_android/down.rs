use super::*;
use smix_adb::NoAnswer;
use smix_adb::packages::NotRemoved;

/// Why the runner's package is still on the device after `uninstall`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallError {
    /// The adb of this machine does not start; the sentence says why.
    Adb(String),
    /// The instrumentation was not stopped, so nothing was removed.
    NotStopped(NoAnswer),
    /// The forwards onto the runner could not be listed.
    ForwardsUnread {
        /// The device asked.
        serial: String,
        /// What became of `adb forward --list`.
        why: NoAnswer,
    },
    /// Forwards onto the runner were left open.
    ForwardsLeft {
        /// The device asked.
        serial: String,
        /// Each host port still forwarded, with what became of its removal.
        left: Vec<(u16, NoAnswer)>,
    },
    /// Whether the package is on the device could not be read.
    PackagesUnread(NoAnswer),
    /// The package was not removed.
    NotRemoved(NotRemoved),
}

impl std::fmt::Display for UninstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UninstallError::Adb(said) => f.write_str(said),
            UninstallError::NotStopped(e) | UninstallError::PackagesUnread(e) => write!(f, "{e}"),
            UninstallError::ForwardsUnread { serial, why } => {
                write!(f, "the forwards on {serial} could not be listed: {why}")
            }
            UninstallError::ForwardsLeft { serial, left } => {
                let left: Vec<String> = left
                    .iter()
                    .map(|(p, why)| format!("host port {p}: {why}"))
                    .collect();
                write!(
                    f,
                    "forwards onto the runner on {serial} were left open: {}",
                    left.join("; ")
                )
            }
            UninstallError::NotRemoved(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for UninstallError {}

/// Why an Android runner was not stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AndroidDownError {
    /// The adb of this machine does not start; the sentence says why.
    Adb(String),
    /// Stopped before acting: there is no place for ledgers, somebody
    /// else's run is on the device, or whose it is could not be read.
    Refused(String),
    /// Something was attempted and did not finish.
    Unfinished {
        /// Every part that did not stop, as `runner down` says it.
        said: String,
        /// What became of `am force-stop`, when it did not stop the runner.
        not_stopped: Option<NoAnswer>,
        /// What became of each forward.
        forwards: ForwardReceipt,
    },
}

impl std::fmt::Display for AndroidDownError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AndroidDownError::Adb(said)
            | AndroidDownError::Refused(said)
            | AndroidDownError::Unfinished { said, .. } => f.write_str(said),
        }
    }
}

impl std::error::Error for AndroidDownError {}

impl AndroidDownError {
    /// The teardown's answer for `serial`, the device a refusal is about.
    pub fn for_device(self, serial: &str) -> DownError {
        match self {
            AndroidDownError::Refused(said) => DownError::refused(Some(serial), said),
            AndroidDownError::Adb(said) | AndroidDownError::Unfinished { said, .. } => {
                DownError::Failed(said)
            }
        }
    }
}

/// Remove the instrumentation package this runner installs.
///
/// `up` installs a package onto the device and `down` only stops it —
/// which left smix able to put something on a phone and unable to take
/// it off. On an emulator that is untidy; on somebody's own device it is
/// smix leaving its things in a house it was let into.
///
/// Stops the instrumentation first: uninstalling a package whose process
/// is running is a harder ask, and the stop is idempotent.
pub fn uninstall(serial: &str) -> Result<(), UninstallError> {
    smix_adb::adb_usable().map_err(UninstallError::Adb)?;
    forwards::force_stop(serial).map_err(UninstallError::NotStopped)?;
    let receipt = forwards::remove_our_forwards(serial);
    if let Some(why) = receipt.unread {
        return Err(UninstallError::ForwardsUnread {
            serial: serial.to_string(),
            why,
        });
    }
    if !receipt.failed.is_empty() {
        return Err(UninstallError::ForwardsLeft {
            serial: serial.to_string(),
            left: receipt.failed,
        });
    }
    // Ask whether it is there before removing it.
    //
    // The tempting shortcut is to run the removal and treat its error as
    // "already gone" — but Android answers a missing package with
    // `DELETE_FAILED_INTERNAL_ERROR`, the same code a device policy that
    // genuinely refuses the removal returns. Reading idempotence out of
    // that string would swallow the real failure. Asking first keeps the
    // two apart: absent is reported as absent, and a refusal stays a
    // refusal.
    let there = smix_adb::packages::installed(serial, TEST_PACKAGE)
        .map_err(UninstallError::PackagesUnread)?;
    if !there {
        println!("runner uninstall: {TEST_PACKAGE} is not installed on {serial}");
        return Ok(());
    }
    smix_adb::packages::uninstall(serial, TEST_PACKAGE).map_err(UninstallError::NotRemoved)?;
    println!("runner uninstall: {TEST_PACKAGE} removed from {serial}");
    Ok(())
}

/// Whether the package [`uninstall`] removes is on the device.
pub fn runner_installed(serial: &str) -> Result<bool, String> {
    smix_adb::packages::installed(serial, TEST_PACKAGE).map_err(String::from)
}

/// Whether the runner's process is on the device: what [`down`]
/// force-stops, asked of the device and not of the host's forward.
///
/// # Errors
///
/// adb could not ask, or the device's answer was not a list of pids.
pub async fn runner_running(serial: &str) -> Result<bool, String> {
    smix_adb::AdbClient::new()
        .process_running(serial, TEST_PACKAGE)
        .await
        .map_err(|e| e.to_string())
}

/// Stop the instrumentation, drop the port forward, and clear the rows.
pub fn down(serial: &str) -> Result<(), DownError> {
    down_with(serial, false).map_err(|e| e.for_device(serial))
}

/// [`down`], and with `take_over` also end a runner a live process other
/// than this one is holding. The consent lives in the flag: only a
/// person who can see whose run it is can decide it should end.
///
/// An Android device has exactly one runner (one instrumentation
/// package, one fixed device-side port), so `down` is not scoped by port:
/// on 2026-08-29 `runner down --device emulator-5554` closed a consumer's
/// port 28080 along with ours. The holder is read before anything is
/// stopped, and a holder that cannot be read stops it too.
pub fn down_with(serial: &str, take_over: bool) -> Result<(), AndroidDownError> {
    down_with_guarded(serial, take_over, || None)
}

pub(crate) fn down_with_guarded(
    serial: &str,
    take_over: bool,
    refusal: impl Fn() -> Option<String>,
) -> Result<(), AndroidDownError> {
    smix_adb::adb_usable().map_err(AndroidDownError::Adb)?;
    let leases = crate::runner::machine_leases().map_err(AndroidDownError::Refused)?;
    crate::holder_gate::android_gate(&leases, serial, take_over, "down").map_err(|e| match e {
        DownError::Refused { why, .. } => AndroidDownError::Refused(why),
        // the gate acts on nothing, so nothing of adb's is in this
        DownError::Failed(said) => AndroidDownError::Unfinished {
            said,
            not_stopped: None,
            forwards: ForwardReceipt::default(),
        },
    })?;
    if let Some(why) = refusal() {
        return Err(AndroidDownError::Refused(why));
    }
    // `am force-stop` on the instrumentation package is what actually
    // ends the server; killing the host-side adb client would leave the
    // on-device process running and the port still answering.
    let stopped = forwards::force_stop(serial);
    let (receipt, denied) = forwards::remove_our_forwards_guarded(serial, &refusal);
    let verdict = down_verdict(serial, stopped.clone(), &receipt);
    if let Some(why) = denied.or_else(refusal) {
        return match verdict {
            Err(prior) => Err(AndroidDownError::Unfinished {
                said: format!("{prior}; {why}"),
                not_stopped: stopped.err(),
                forwards: receipt,
            }),
            // it was asked before the stop too, so this one came after it
            Ok(closed) => Err(AndroidDownError::Unfinished {
                said: format!("the runner on {serial} was stopped ({closed}), and then: {why}"),
                not_stopped: None,
                forwards: receipt,
            }),
        };
    }
    if let Err(e) = settle_android_rows(&leases, serial, &verdict) {
        eprintln!("runner down: lease ledger not updated: {e}");
    }
    match verdict {
        Ok(closed) => {
            println!("{closed}");
            Ok(())
        }
        Err(e) => Err(AndroidDownError::Unfinished {
            said: e.to_string(),
            not_stopped: stopped.err(),
            forwards: receipt,
        }),
    }
}

/// Is the runner answering on this port built from a different smix?
///
/// `None` is "too old to say", not "different". A runner that predates
/// the `runnerVersion` field answers the legacy body, and reading that
/// as a mismatch would reinstall on every `up` against it -- turning a
/// runner this cannot judge into one it keeps replacing.
///
/// Named and separate so it can be put in front of both answers without
/// a device: the way to see this decide wrong on a real one is to let it
/// drive somebody else's runner, which is the thing it exists to stop.
pub fn runner_is_not_ours(running: Option<&str>, ours: &str) -> bool {
    running.is_some_and(|v| v != ours)
}

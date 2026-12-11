use super::*;

/// The last lines of the instrumentation's log.
pub(crate) fn log_tail(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

/// What the instrumentation's log at `log` says about why it ended or
/// never answered.
///
/// The only place a log line picks a cause: each recognised line is
/// Android's own output, compared whole (the taken-connection line carries
/// a proxy object's id between its two fixed halves); a log with none of
/// them is `Unrecognised`, and one that could not be read is `Unread`.
pub(crate) fn instrumentation_ended_because(log: &Path) -> EndedBecause {
    let text = match std::fs::read_to_string(log) {
        Ok(text) => text,
        Err(e) => return EndedBecause::Unread(e.to_string()),
    };
    let mut lines = text.lines();
    if lines.clone().any(|line| {
        line.strip_prefix(TAKEN_HEAD)
            .is_some_and(|rest| rest.ends_with(TAKEN_TAIL))
    }) {
        return EndedBecause::AnotherClient;
    }
    if lines.any(|line| line == NOT_ATTACHED) {
        return EndedBecause::DidNotAttach;
    }
    EndedBecause::Unrecognised
}

/// The start of the line `UiAutomation.connect` throws with when another
/// client holds the connection; the proxy's id follows it.
const TAKEN_HEAD: &str = "java.lang.IllegalStateException: UiAutomationService android.accessibilityservice.IAccessibilityServiceClient$Stub$Proxy@";
/// The end of that line, written right after the proxy's id.
const TAKEN_TAIL: &str = "already registered!";
/// The line `am instrument` writes when the activity manager killed a
/// process that did not attach in time.
const NOT_ATTACHED: &str = "INSTRUMENTATION_RESULT: shortMsg=failed to attach";

/// A cause of an instrumentation that ended or never answered, as the
/// platform's own log line names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndedBecause {
    /// Another UiAutomation client holds the device's accessibility
    /// connection.
    AnotherClient,
    /// The activity manager gave up on a starting process that did not
    /// attach in time.
    DidNotAttach,
    /// The log names no cause smix recognises.
    Unrecognised,
    /// The log could not be read; what the system said.
    Unread(String),
}

impl EndedBecause {
    /// The cause in words, or that the log could not be read; `None` when
    /// the log named no cause smix recognises.
    #[must_use]
    pub fn says(&self) -> Option<String> {
        let why = match self {
            // Android allows one UiAutomation connection at a time. Another
            // client holding it makes this one fail as it connects, and the
            // log says so near its top, above a stack trace longer than any
            // tail.
            EndedBecause::AnotherClient => {
                "Another UiAutomation client holds the device's accessibility connection — \
                 `uiautomator events`, another instrumentation, or another tool's runner — \
                 and Android allows one at a time. Stop it and bring the runner up again."
            }
            // The activity manager gives a starting process a fixed time to
            // attach and kills it after. Measured once in a release gate
            // with the machine at load 20; the same bring-up passed alone
            // moments later.
            EndedBecause::DidNotAttach => {
                "Android gave up starting the runner's process: it did not attach within \
                 the time the system allows a starting process, which a heavily loaded \
                 machine or device can exceed. Nothing is wrong with the runner; bring it \
                 up again once the load has come down."
            }
            EndedBecause::Unrecognised => return None,
            EndedBecause::Unread(said) => {
                return Some(format!(
                    "The instrumentation's log could not be read: {said}."
                ));
            }
        };
        Some(why.to_string())
    }
}

/// Record the runner just started, or stop it on the host and on the
/// device and say why: a runner no ledger names is one no `down` finds.
pub(crate) fn record_or_abandon(
    serial: &str,
    port: u16,
    child: &mut std::process::Child,
    bundle: Option<String>,
    log: &Path,
) -> Result<(), StartError> {
    let pid = child.id();
    let Err(unrecorded) = record_android_lease(serial, port, pid, bundle) else {
        return Ok(());
    };
    // one that already ended is only collected, and its log is whole
    let abandoned = Abandoned {
        pid,
        host: child.kill().and_then(|()| child.wait()),
        device: forwards::force_stop(serial),
    };
    Err(match unrecorded {
        Unrecorded::Exited => StartError::Exited {
            port,
            because: instrumentation_ended_because(log),
            tail: log_tail(log),
            abandoned,
        },
        Unrecorded::Unwritable(error) => StartError::Unwritable { error, abandoned },
        Unrecorded::Unreadable(error) => StartError::Unreadable { error, abandoned },
    })
}

/// Why the runner just started has no row.
enum Unrecorded {
    /// It ended before the process table could name it.
    Exited,
    /// The ledger was not written.
    Unwritable(Unwritable),
    /// The process table did not answer.
    Unreadable(smix_lease::procinfo::ProcUnreadable),
}

/// Record this runner in the device's ledger.
///
/// The host-side process outlives `runner up`, and what it leaves on the
/// device outlives the host-side process. A row is what lets a later
/// command find both and end them in the right order. A row with no start
/// time matches nothing, so a process the table does not name gets none.
fn record_android_lease(
    serial: &str,
    port: u16,
    pid: u32,
    bundle: Option<String>,
) -> Result<(), Unrecorded> {
    let leases = crate::runner::machine_leases()
        .map_err(|said| Unrecorded::Unwritable(Unwritable::NoPlace(said)))?;
    let proc = match smix_lease::holder::identify_checked(pid) {
        Ok(Some(proc)) => proc,
        Ok(None) => return Err(Unrecorded::Exited),
        Err(e) => return Err(Unrecorded::Unreadable(e)),
    };
    let row = smix_lease::Resource::AndroidRunner {
        port,
        serial: serial.to_string(),
        proc,
        bundle,
    };
    smix_lease::store::add_resource(&leases, serial, row)
        .map_err(|e| Unrecorded::Unwritable(Unwritable::Ledger(e)))
}

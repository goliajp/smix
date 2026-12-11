use super::*;

/// The last lines of the instrumentation's log.
pub(crate) fn log_tail(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

/// A cause the instrumentation's own output names.
///
/// Each is a line the platform writes, matched whole; a log that names
/// none of them is left to its tail.
pub(crate) fn instrumentation_ended_because(log: &str) -> Option<EndedBecause> {
    ENDED_BECAUSE.iter().find_map(|(needles, why)| {
        log.lines()
            .any(|line| needles.iter().all(|needle| line.contains(needle)))
            .then_some(*why)
    })
}

/// A cause of an instrumentation that ended or never answered, as the
/// platform's own log line names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndedBecause {
    /// Another UiAutomation client holds the device's accessibility
    /// connection.
    AnotherClient,
    /// The activity manager gave up on a starting process that did not
    /// attach in time.
    DidNotAttach,
}

impl EndedBecause {
    /// The cause in words.
    #[must_use]
    pub fn says(self) -> &'static str {
        match self {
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
        }
    }
}

/// What the platform writes, and what it means.
const ENDED_BECAUSE: &[(&[&str], EndedBecause)] = &[
    (
        &["UiAutomationService", "already registered"],
        EndedBecause::AnotherClient,
    ),
    (&["shortMsg=failed to attach"], EndedBecause::DidNotAttach),
];

/// Record the runner just started, or stop it on the host and on the
/// device and say why: a runner no ledger names is one no `down` finds.
pub(crate) fn record_or_abandon(
    serial: &str,
    port: u16,
    child: &mut std::process::Child,
    bundle: Option<String>,
) -> Result<(), String> {
    let pid = child.id();
    let recorded = crate::runner::machine_leases()
        .and_then(|leases| record_android_lease(&leases, serial, port, pid, bundle));
    let Err(e) = recorded else {
        return Ok(());
    };
    let why = format!("the runner could not be recorded in the device ledger: {e}");
    let said = crate::runner_rows::abandon(child, &why);
    Err(match forwards::force_stop(serial) {
        Ok(()) => said,
        Err(stop) => format!("{said}; and on the device: {stop}"),
    })
}

/// Record this runner in the device's ledger.
///
/// The host-side process outlives `runner up`, and what it leaves on the
/// device outlives the host-side process. A row is what lets a later
/// command find both and end them in the right order.
fn record_android_lease(
    leases: &smix_lease::store::LeaseDir,
    serial: &str,
    port: u16,
    pid: u32,
    bundle: Option<String>,
) -> Result<(), String> {
    use smix_lease::store;
    let proc = store::proc_row(pid, smix_lease::holder::identify_checked(pid))?;
    let row = smix_lease::Resource::AndroidRunner {
        port,
        serial: serial.to_string(),
        proc,
        bundle,
    };
    store::add_resource(leases, serial, row).map_err(|e| e.to_string())
}

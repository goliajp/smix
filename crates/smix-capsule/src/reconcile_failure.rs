//! Why an owed close was attempted and did not happen, one variant for
//! each place reconcile gives up, each with what its sentence names.

use smix_lease::procinfo::ProcUnreadable;

/// A close reconcile attempted that did not finish.
#[derive(Debug)]
pub enum CloseFailure {
    /// The process table did not answer for the recorded pid, so nothing
    /// was signalled.
    ProcessUnread {
        /// The recorded pid.
        pid: u32,
        /// What the process table answered.
        error: ProcUnreadable,
    },
    /// SIGINT could not be sent to a recording.
    RecordingNotInterrupted {
        /// The recorder's pid.
        pid: u32,
        /// The file it records to.
        path: String,
        /// Why `kill` did not send the signal.
        error: String,
    },
    /// A recording took SIGINT and was still running 10 s later.
    RecordingIgnoredInterrupt {
        /// The recorder's pid.
        pid: u32,
        /// The file it records to.
        path: String,
    },
    /// The launcher of an iOS runner could not be read.
    RunnerLauncherUnread {
        /// The runner's port.
        port: u16,
        /// What the process table answered.
        error: ProcUnreadable,
    },
    /// The teardown of an iOS runner was attempted and did not finish.
    RunnerNotStopped {
        /// The runner's port.
        port: u16,
        /// What the teardown said.
        error: String,
    },
    /// A supervisor outlived SIGTERM and SIGKILL could not be sent.
    SupervisorNotKilled {
        /// The supervisor's pid.
        pid: u32,
        /// Why SIGTERM was not sent, when it was not.
        term: Option<String>,
        /// Why SIGKILL was not sent.
        error: String,
    },
    /// SIGTERM could not be sent to a port forwarder.
    ForwardNotSignalled {
        /// The forwarded local port.
        local_port: u16,
        /// Why `kill` did not send the signal.
        error: String,
    },
    /// A port forwarder took SIGTERM and was still running 5 s later.
    ForwardIgnoredTerm {
        /// The forwarded local port.
        local_port: u16,
        /// The forwarder's pid.
        pid: u32,
    },
    /// `simctl shutdown` failed.
    Shutdown {
        /// The simulator.
        udid: String,
        /// simctl's error.
        error: smix_simctl::DeviceControlError,
    },
    /// A ledger row of a kind a newer smix wrote.
    NewerRow {
        /// The row's kind.
        kind: String,
    },
    /// The settings went back and the ledger that lists them could not be
    /// opened or cleared.
    SettingsStillListed {
        /// The device.
        device_id: String,
        /// Why the ledger was not cleared.
        error: String,
    },
    /// One or more settings were not put back, newest first.
    SettingsNotRestored(Vec<smix_target::environment::NotPutBack>),
    /// `adb reverse --remove` did not remove the route.
    ReverseNotRemoved(smix_adb::forwarding::ReverseError),
    /// An emulator smix booted was not stopped.
    EmulatorNotStopped(smix_adb::shutdown::StopError),
    /// An emulator adb does not list was not seen to end: its process still
    /// runs and smix may not end it, or whether it runs was not read.
    EmulatorProcessLeft {
        /// The emulator.
        serial: String,
        /// The process, and why it was left.
        why: String,
    },
    /// The host-side process of an Android runner could not be read.
    AndroidRunnerUnread {
        /// The device.
        serial: String,
        /// The runner's port.
        port: u16,
        /// What the process table answered.
        error: ProcUnreadable,
    },
    /// The teardown of an Android runner was attempted and did not finish.
    AndroidRunnerNotStopped {
        /// The device.
        serial: String,
        /// The runner's port.
        port: u16,
        /// What the teardown said.
        error: String,
    },
}

impl std::fmt::Display for CloseFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use smix_simctl::DeviceControlError as E;
        match self {
            Self::ProcessUnread { pid, error } => {
                write!(f, "pid {pid} could not be read, not signalled: {error}")
            }
            Self::RecordingNotInterrupted { pid, path, error } => write!(
                f,
                "recording pid {pid} could not be interrupted: {error} — {path} is still being written"
            ),
            Self::RecordingIgnoredInterrupt { pid, path } => write!(
                f,
                "recording pid {pid} ignored SIGINT for 10s — {path} may be truncated; \
                 left running rather than hard-killed"
            ),
            Self::RunnerLauncherUnread { port, error } => {
                write!(f, "runner on port {port}: launcher unreadable: {error}")
            }
            Self::RunnerNotStopped { port, error } => {
                write!(f, "runner on port {port} did not stop: {error}")
            }
            Self::SupervisorNotKilled { pid, term, error } => {
                let term = term
                    .as_ref()
                    .map_or_else(String::new, |t| format!(" ({t})"));
                write!(
                    f,
                    "supervisor pid {pid} outlived SIGTERM{term} and SIGKILL could not be sent: {error}"
                )
            }
            Self::ForwardNotSignalled { local_port, error } => {
                write!(
                    f,
                    "port forward on {local_port} could not be stopped: {error}"
                )
            }
            Self::ForwardIgnoredTerm { local_port, pid } => write!(
                f,
                "port forward on {local_port} (pid {pid}) ignored SIGTERM for 5s"
            ),
            Self::Shutdown { udid, error } => match error {
                E::NonZeroExit { stderr, .. } => {
                    write!(f, "simctl shutdown {udid} failed: {stderr}")
                }
                E::Spawn(error) => write!(f, "could not run simctl shutdown {udid}: {error}"),
                // the error is non-exhaustive: every other variant, and a
                // later one, is said in its own words
                error => write!(f, "{error}"),
            },
            Self::NewerRow { kind } => write!(
                f,
                "a ledger row of kind `{kind}` was written by a newer smix than this \
                 one; it cannot be closed from here, so this teardown is incomplete"
            ),
            Self::SettingsStillListed { device_id, error } => write!(
                f,
                "{device_id}: settings put back, but the ledger still lists them: {error}"
            ),
            Self::SettingsNotRestored(each) => {
                let each: Vec<String> = each.iter().map(ToString::to_string).collect();
                write!(f, "{}", each.join("; "))
            }
            Self::ReverseNotRemoved(error) => write!(f, "{error}"),
            Self::EmulatorNotStopped(error) => write!(f, "{error}"),
            Self::EmulatorProcessLeft { why, .. } => f.write_str(why),
            Self::AndroidRunnerUnread {
                serial,
                port,
                error,
            } => write!(
                f,
                "android runner on {serial}:{port}: host-side process unreadable: {error}"
            ),
            Self::AndroidRunnerNotStopped {
                serial,
                port,
                error,
            } => write!(f, "android runner on {serial}:{port} did not stop: {error}"),
        }
    }
}

impl std::error::Error for CloseFailure {}

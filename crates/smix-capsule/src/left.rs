//! What a failed `runner up`, `capsule up` or `runner cycle` leaves behind,
//! said on its own line after the failure's own words so the caller can
//! take it back.

/// One thing a failed command leaves on the device. Its `Display` begins
/// with the line break that separates it from the failure's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// The simulator this command booted stays booted.
    SimulatorBooted {
        /// The simulator.
        udid: String,
    },
    /// The runner this command started is up and recorded on its port.
    RunnerUpAndRecorded {
        /// The device.
        udid: String,
        /// The runner's port.
        port: u16,
    },
    /// The runner is recorded; the supervisor started beside it is not.
    SupervisorUnrecorded {
        /// The device.
        udid: String,
        /// The runner's port.
        port: u16,
        /// The supervisor no row records.
        sup_pid: u32,
    },
    /// A cycle stopped the runner that was there and started none.
    PreviousRunnerStopped {
        /// The device.
        udid: String,
        /// The port the stopped runner served.
        port: u16,
    },
    /// The capture this command started gave no rollback token, so it was
    /// not stopped.
    CaptureNotRolledBack {
        /// The simulator.
        udid: String,
    },
    /// Runner (and capture) are up; no capsule state was written, so
    /// `capsule down` does not find them.
    CapsuleUnrecorded {
        /// The simulator.
        udid: String,
        /// The runner's port.
        port: u16,
        /// Whether a capture was started too.
        capture: bool,
    },
}

impl std::fmt::Display for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Left::SimulatorBooted { udid } => write!(
                f,
                "\nLeft on {udid}: the simulator this command booted stays booted \
                 (smix sim shutdown --device {udid} stops it)"
            ),
            Left::RunnerUpAndRecorded { udid, port } => write!(
                f,
                "\nLeft on {udid}: the runner this command started, up and recorded on port {port} \
                 (smix runner down --device {udid} stops it)"
            ),
            Left::SupervisorUnrecorded {
                udid,
                port,
                sup_pid,
            } => write!(
                f,
                "\nLeft on {udid}: the runner this command started, recorded on port {port}, and \
                 its supervisor pid {sup_pid}, which no row records \
                 (smix runner down --device {udid} stops the runner)"
            ),
            Left::PreviousRunnerStopped { udid, port } => write!(
                f,
                "\nNothing runs on {udid} for port {port}: the runner that was there before this \
                 command was stopped and not replaced"
            ),
            Left::CaptureNotRolledBack { udid } => write!(
                f,
                "\nLeft on {udid}: the capture this command started; the capture server gave no \
                 rollback token, so it was not stopped"
            ),
            Left::CapsuleUnrecorded {
                udid,
                port,
                capture,
            } => {
                let capture = if *capture { " and the capture" } else { "" };
                write!(
                    f,
                    "\nLeft on {udid}: the runner on port {port}{capture} this command started; \
                     no capsule state was written, so capsule down does not find them \
                     (smix runner down --device {udid} stops the runner)"
                )
            }
        }
    }
}

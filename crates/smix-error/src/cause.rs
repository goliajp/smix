use serde::{Deserialize, Serialize};

use crate::FailureCode;

/// Whose failure it is: the one of seven parties a failure is laid at.
///
/// Every failure carries one, with no default — a construction site
/// either knows, or says `Unknown` and names the evidence it lacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cause {
    /// smix's own judgement or execution went wrong.
    Smix,
    /// The app did not behave as the flow expects.
    App,
    /// The app's backend answered wrong, late, or without the data.
    Server,
    /// The machine running the device.
    Host,
    /// The simulator or emulator itself.
    Device,
    /// The flow is written wrong.
    Flow,
    /// smix cannot tell which of the others it is.
    Unknown,
}

impl Cause {
    /// Every cause, once.
    pub const ALL: &'static [Cause] = &[
        Cause::Smix,
        Cause::App,
        Cause::Server,
        Cause::Host,
        Cause::Device,
        Cause::Flow,
        Cause::Unknown,
    ];

    /// The lowercase word a failure carries under `cause`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Cause::Smix => "smix",
            Cause::App => "app",
            Cause::Server => "server",
            Cause::Host => "host",
            Cause::Device => "device",
            Cause::Flow => "flow",
            Cause::Unknown => "unknown",
        }
    }
}

impl FailureCode {
    /// The cause this code usually has. A site that knows better says so:
    /// this is where a code falls when nothing else is known, not a
    /// substitute for looking.
    #[must_use]
    pub const fn usual_cause(self) -> Cause {
        match self {
            FailureCode::ElementNotFound
            | FailureCode::NotVisible
            | FailureCode::NotEnabled
            | FailureCode::Ambiguous
            | FailureCode::Timeout
            | FailureCode::AssertionFailed
            | FailureCode::AppNotRunning
            | FailureCode::SimulatorNotBooted
            | FailureCode::TapMissed
            | FailureCode::CoordinateSpaceMismatch
            | FailureCode::DriverError
            | FailureCode::CaptureBackpressure
            | FailureCode::AppNotInForeground => Cause::Unknown,
        }
    }
}

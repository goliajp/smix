use super::*;
use crate::device_fence::Refused;
use crate::runner_rows::RowKind;
use smix_simctl::DeviceControlError;

/// Why an iOS runner was not brought up, by the step that stopped it.
#[derive(Debug, thiserror::Error)]
pub enum UpError {
    /// This machine has no place to keep device ledgers; the sentence.
    #[error("{0}")]
    NoLedgers(String),
    /// The simulator is not smix's to drive.
    #[error(transparent)]
    Fenced(Refused),
    /// No app was named and the default one was not asked for.
    #[error(
        "no --app passed; the runner would latch to the \
         built-in default (com.apple.Preferences) and every \
         subsequent /tree call would report Preferences as the \
         app.\n\n\
         fix: pass --app <your-app-bundle-id>, e.g.\n\
           smix runner up --device <device> --app com.example.app\n\n\
         to keep the legacy default (v1.0.3 behavior), export\n\
           SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE=1\n\
         — but expect empty a11y trees until you re-attach a \
         real target."
    )]
    NoApp,
    /// The ledger could not say which runner is on the port; the sentence.
    #[error("{0}")]
    RunnerUnread(String),
    /// The ledgers give the port to another device's runner or forward, whose
    /// process has not ended; no runner was started.
    #[error("{message}")]
    PortRecordedForAnother {
        /// The port asked for.
        port: u16,
        /// The device it is recorded for.
        device: String,
        /// What is recorded there.
        what: RowKind,
        /// The process the row names.
        pid: u32,
        /// The refusal.
        message: String,
    },
    /// Something already answers on the port and is not taken over.
    #[error("{message}")]
    Serving {
        /// Whose server it is.
        by: ServedBy,
        /// The refusal.
        message: String,
    },
    /// `SMIX_RUNNER_UP_TIMEOUT_SECS` is no whole number of seconds; the
    /// sentence.
    #[error("{0}")]
    NotSeconds(String),
    /// An attempt failed.
    #[error(transparent)]
    Attempt(#[from] AttemptError),
    /// Every attempt ran out of time.
    #[error("{message}")]
    GaveUp {
        /// What the bring-up was still waiting for.
        waited: StillWaiting,
        /// What was tried, with the end of the runner's log.
        message: String,
    },
    /// The app could not be brought to the front for the second attempt.
    #[error("{}", relaunch_words(.udid, .bundle.as_deref(), .error))]
    Relaunch {
        /// The simulator.
        udid: String,
        /// The app.
        bundle: Option<String>,
        /// What `simctl launch` said.
        #[source]
        error: DeviceControlError,
    },
    /// A runner already there was cycled in place, and that failed.
    #[error(transparent)]
    Cycle(Box<CycleError>),
}

fn relaunch_words(udid: &str, bundle: Option<&str>, error: &DeviceControlError) -> String {
    match error {
        DeviceControlError::NonZeroExit { stderr, .. } => format!(
            "the first attempt timed out and the second one could not start {} on {udid}: {stderr}",
            bundle.unwrap_or("<id>")
        ),
        DeviceControlError::Spawn(error) => format!("run simctl launch: {error}"),
        other => other.to_string(),
    }
}

/// Why `runner cycle` did not bring its runner back.
#[derive(Debug, thiserror::Error)]
pub enum CycleError {
    /// This machine has no place to keep device ledgers; the sentence.
    #[error("{0}")]
    NoLedgers(String),
    /// The ledger could not say which runner is on the port; the sentence.
    #[error("{0}")]
    RunnerUnread(String),
    /// No runner is recorded on the port.
    #[error(
        "no runner recorded on port {0} — cycle only cycles a known runner; \
         run `smix runner up --device <device> --app <bundle-id>` for a cold start"
    )]
    NotRecorded(u16),
    /// No runner is recorded for the device.
    #[error(
        "no runner is recorded for {0}, so there is none to cycle. \
         `smix runner up --device {0} --app <bundle-id>` starts one."
    )]
    DeviceNotRecorded(String),
    /// Another device is, or may be, recorded on the runner's port, so what
    /// answers there may not be this runner.
    #[error("{message}")]
    PortShared {
        /// The port.
        port: u16,
        /// The refusal, naming the other device.
        message: String,
    },
    /// The phone is not registered any more, or whether it is could not be
    /// read: the runner there was sent nothing more.
    #[error("{refused}\n{}", smix_target::registration::left_on(.udid, *.port, &[]))]
    Refused {
        /// Why it may not be reached.
        refused: smix_lease::reach::Refused,
        /// The phone.
        udid: String,
        /// The runner's port.
        port: u16,
    },
    /// How the runner was built could not be read from this machine's
    /// records; the sentence.
    #[error("{0}")]
    Rebuild(String),
    /// The runner was not torn down.
    #[error(transparent)]
    Down(DownError),
    /// The runner was torn down and not brought back.
    #[error(transparent)]
    Up(UpError),
    /// The Android runner was not stopped, so none was started.
    #[error(transparent)]
    AndroidDown(crate::runner_android::AndroidDownError),
    /// The Android runner was stopped and did not come back.
    #[error(transparent)]
    AndroidUp(Box<crate::runner_android::AndroidUpError>),
    /// A failure after the teardown, and what it leaves on the device;
    /// judged as `error` is.
    #[error("{error}{left}")]
    Left {
        /// The failure's own words and type.
        error: Box<CycleError>,
        /// What the cycle leaves on the device.
        left: crate::left::Left,
    },
}

/// Why `runner supervise` stopped.
#[derive(Debug, thiserror::Error)]
pub enum SuperviseError {
    /// This machine has no place to keep device ledgers; the sentence.
    #[error("{0}")]
    NoLedgers(String),
    /// The ledger could not say which runner is on the port; the sentence.
    #[error("{0}")]
    RunnerUnread(String),
    /// No runner is recorded on the port.
    #[error(
        "no runner recorded on port {0} — supervise attaches to a known runner; \
         run `smix runner up --device <device> --app <id>` first"
    )]
    NotRecorded(u16),
    /// No runner is recorded for the device, or not any more.
    #[error(
        "no runner is recorded for {0}, so there is none to supervise. \
         `smix runner up --device {0} --app <bundle-id>` starts one."
    )]
    DeviceNotRecorded(String),
    /// The device's runner is recorded on another port than the one this
    /// supervisor was started for.
    #[error(
        "the runner recorded for {udid} is on port {recorded}, and this supervisor was \
         started for the one on port {watched} — nothing was cycled. \
         `smix runner supervise --device {udid}` watches the one on {recorded}."
    )]
    MovedPort {
        /// The device.
        udid: String,
        /// The port the supervisor attached to.
        watched: u16,
        /// The port its ledger records now.
        recorded: u16,
    },
    /// The device's runner is another process than the one this supervisor
    /// was started for.
    #[error(
        "the runner recorded for {udid} is another process by now ({recorded}) than the one \
         this supervisor watches ({watched}) — the one there now is not cycled. `smix runner supervise --device {udid}` \
         watches the one recorded now."
    )]
    Replaced {
        /// The device.
        udid: String,
        /// The process the supervisor attached to: its pid and start time.
        watched: String,
        /// The process its ledger records now, in the same words.
        recorded: String,
    },
    /// The runner is on a phone that is not registered any more, or whose
    /// registry could not be read. It was not probed and not cycled.
    #[error("supervise: {why}\n{}", smix_target::registration::left_on(.udid, *.port, &[]))]
    Unregistered {
        /// The phone.
        udid: String,
        /// The port of its runner.
        port: u16,
        /// Why it may not be reached.
        why: smix_target::Unregistered,
    },
    /// The runner's row names no log to watch; the sentence.
    #[error("{0}")]
    NoLog(String),
    /// The runner had to be cycled too often.
    #[error(
        "supervise: {cycles} cycles inside {window:?} — bailing so a monitoring layer can escalate"
    )]
    Storm {
        /// How many cycles fell inside the window.
        cycles: usize,
        /// The window.
        window: std::time::Duration,
        /// What asked for the cycle that was not made.
        trigger: CycleTrigger,
    },
    /// A cycle failed.
    #[error("supervise: cycle failed: {0}")]
    Cycle(#[source] CycleError),
}

/// What makes `runner supervise` cycle its runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CycleTrigger {
    /// The supervisor's own `/health` probe of the runner's port on this
    /// machine failed three times in a row.
    Health,
    /// xcodebuild's log of the runner said the test run was interrupted.
    XcodebuildLog {
        /// The log line.
        line: String,
    },
}

impl CycleTrigger {
    /// How the supervisor names the trigger in its own messages.
    pub(crate) fn words(&self) -> &'static str {
        match self {
            Self::Health => "health trigger",
            Self::XcodebuildLog { .. } => "interrupt hit",
        }
    }
}

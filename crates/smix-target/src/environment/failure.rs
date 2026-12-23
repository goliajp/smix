//! Why a setting could not be set, read or put back, one variant for each
//! place that gives up, each with what its sentence names, and whose
//! failure each is.

use smix_error::Cause;

/// A command of a setting's that did not run to its end.
#[derive(Debug, thiserror::Error)]
pub enum StepFailure {
    /// The adb the command runs through could not be had, in its own words.
    #[error("{0}")]
    NoAdb(String),
    /// The command could not be started.
    #[error("{}: {error}", args.join(" "))]
    NotStarted {
        /// The command's arguments.
        args: Vec<String>,
        /// Why it did not start.
        error: std::io::Error,
    },
    /// The command had not ended when its time was up, and was ended.
    #[error("`{}` did not answer in {} s", args.join(" "), after.as_secs())]
    TimedOut {
        /// The command's arguments.
        args: Vec<String>,
        /// The limit that passed.
        after: std::time::Duration,
    },
    /// The command ran and answered in failure: a non-zero exit, or `KO:`
    /// from an emulator's console.
    #[error("`{}` answered {}{}", args.join(" "), stdout.trim(), stderr.trim())]
    Answered {
        /// The command's arguments.
        args: Vec<String>,
        /// What it wrote to standard output.
        stdout: String,
        /// What it wrote to standard error.
        stderr: String,
    },
}

/// An answer to a read that names no value.
#[derive(Debug, thiserror::Error)]
pub enum Unparsed {
    /// The answer is not one this reads.
    #[error("{setting}: could not read {answer:?}")]
    Answer {
        /// The setting read.
        setting: String,
        /// The first answer, trimmed.
        answer: String,
    },
    /// An emulator's network speed or latency is set to something smix
    /// does not set.
    #[error(
        "network: the emulator's speed or latency is already set by something else; smix will \
         not change what it could not put back"
    )]
    NetworkSetElsewhere,
}

/// Why a setting could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadFailure {
    /// No command reads it on this device, in the words of the table that
    /// says so.
    #[error("{0}")]
    NoCommand(String),
    /// A command that reads it did not run to its end.
    #[error(transparent)]
    Step(StepFailure),
    /// The answer names no value.
    #[error(transparent)]
    Unparsed(Unparsed),
}

/// Why a setting is not the value it was set to.
#[derive(Debug, thiserror::Error)]
pub enum PutFailure {
    /// No command sets it on this device, in the words of the table that
    /// says so.
    #[error("{0}")]
    NoCommand(String),
    /// A command that sets it did not run to its end.
    #[error(transparent)]
    Step(StepFailure),
    /// It was set and reads back as another value.
    #[error("{setting} was set to {value:?} and reads back {now:?}")]
    ReadsBack {
        /// The setting.
        setting: String,
        /// What it was set to.
        value: String,
        /// What it reads back as.
        now: String,
    },
    /// It was set and could not be read back.
    #[error("{setting} was set to {value:?} and could not be read back: {why}")]
    NotReadBack {
        /// The setting.
        setting: String,
        /// What it was set to.
        value: String,
        /// Why the read failed.
        why: ReadFailure,
    },
}

impl From<super::NotAsSet> for PutFailure {
    fn from(not: super::NotAsSet) -> Self {
        match not {
            super::NotAsSet::ReadsBack {
                setting,
                value,
                now,
            } => Self::ReadsBack {
                setting,
                value,
                now,
            },
            super::NotAsSet::NotReadBack {
                setting,
                value,
                why,
            } => Self::NotReadBack {
                setting,
                value,
                why,
            },
        }
    }
}

/// A setting a restore did not put back.
#[derive(Debug, thiserror::Error)]
#[error("{setting} not put back to {before:?}: {why}")]
pub struct NotPutBack {
    /// The setting.
    pub setting: String,
    /// The value it was to be put back to.
    pub before: String,
    /// Why it was not.
    pub why: PutFailure,
}

impl NotPutBack {
    /// Whose failure it is; [`Cause::Unknown`] where the tool answered in
    /// failure and only its words say why.
    pub fn cause(&self) -> Cause {
        self.why.cause()
    }
}

impl PutFailure {
    /// Whose failure it is, as [`NotPutBack::cause`] says.
    pub fn cause(&self) -> Cause {
        match self {
            // a ledger row of this machine names a setting this smix has no
            // command for on this device, as a row of a newer smix's is
            PutFailure::NoCommand(_) => Cause::Host,
            PutFailure::Step(step) => step.cause(),
            // the device took the command and holds another value
            PutFailure::ReadsBack { .. } => Cause::Device,
            PutFailure::NotReadBack { why, .. } => why.cause(),
        }
    }
}

impl ReadFailure {
    /// Whose failure it is, as [`NotPutBack::cause`] says.
    pub fn cause(&self) -> Cause {
        match self {
            ReadFailure::NoCommand(_) => Cause::Host,
            ReadFailure::Step(step) => step.cause(),
            // the tool answered and smix could not read the answer
            ReadFailure::Unparsed(Unparsed::Answer { .. }) => Cause::Smix,
            // the emulator's network is set to what smix does not set
            ReadFailure::Unparsed(Unparsed::NetworkSetElsewhere) => Cause::Device,
        }
    }
}

impl StepFailure {
    /// Whose failure it is, as [`NotPutBack::cause`] says.
    pub fn cause(&self) -> Cause {
        match self {
            // the tool of this machine could not be had or started, or did
            // not come back
            StepFailure::NoAdb(_)
            | StepFailure::NotStarted { .. }
            | StepFailure::TimedOut { .. } => Cause::Host,
            StepFailure::Answered { .. } => Cause::Unknown,
        }
    }
}

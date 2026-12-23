//! Read, change and restore settings on the selected simulator or emulator.

use smix_adb::bounded::{DEVICE_BOUND, Unfinished, output_within};
use smix_adb::environment::Channel;
use smix_error::Cause;
use smix_lease::environment::EnvChange;
use smix_runner_wire::{ReadOutcome, ReadValue};

pub mod commands;
mod failure;
pub mod tag;
mod whose;
use commands::{Command, Tool};
pub use failure::{NotPutBack, PutFailure, ReadFailure, StepFailure, Unparsed};
pub use whose::{another_avd, name_the_one_there, not_put_on};

/// Makes the `adb` command a step runs, the device not yet named.
pub type Adb<'a> = &'a dyn Fn() -> Result<std::process::Command, String>;

/// Run one command against `device_id`; its standard output.
///
/// # Errors
///
/// It could not start, or it exited unsuccessfully; the words say which.
pub fn run(device_id: &str, c: &Command, adb: Adb<'_>) -> Result<String, String> {
    step(device_id, c, adb).map_err(|e| e.to_string())
}

fn step(device_id: &str, c: &Command, adb: Adb<'_>) -> Result<String, StepFailure> {
    let over_adb = |channel: Channel, bound| {
        let mut p = channel
            .command(device_id, adb)
            .map_err(StepFailure::NoAdb)?;
        Ok(output_within(p.args(&c.args), bound))
    };
    let ended = match c.tool {
        Tool::Simctl => smix_simctl::blocking::command()
            .args(&c.args)
            .output()
            .map_err(Unfinished::NotRun),
        Tool::AdbShell => over_adb(Channel::Shell, DEVICE_BOUND)?,
        // the console answers `network speed` as it answers its name: at
        // once, or not at all
        Tool::AdbEmu => over_adb(Channel::Console, smix_adb::AVD_NAME_BOUND)?,
    };
    let out = ended.map_err(|why| match why {
        Unfinished::NotRun(error) => StepFailure::NotStarted {
            args: c.args.clone(),
            error,
        },
        Unfinished::TimedOut { after } => StepFailure::TimedOut {
            args: c.args.clone(),
            after,
        },
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() && !stdout.starts_with("KO:") {
        Ok(stdout)
    } else {
        Err(StepFailure::Answered {
            args: c.args.clone(),
            stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// What `setting` holds on `device_id` now, in the device's spelling.
///
/// # Errors
///
/// It cannot be read there, or its answer was not understood.
pub fn current(
    device_id: &str,
    setting: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<String, String> {
    read_now(device_id, setting, app, adb).map_err(|e| e.to_string())
}

fn read_now(
    device_id: &str,
    setting: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<String, ReadFailure> {
    let answers = commands::read(device_id, setting, app)
        .map_err(ReadFailure::NoCommand)?
        .iter()
        .map(|c| step(device_id, c, adb))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ReadFailure::Step)?;
    commands::parsed(device_id, setting, &answers).map_err(ReadFailure::Unparsed)
}

/// Whether a setting that was set reads back as the value asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBack {
    outcome: ReadOutcome,
    whose: Option<Cause>,
    read: Option<ReadValue>,
    why: Option<String>,
}

impl ReadBack {
    /// What reading the setting could establish.
    #[must_use]
    pub fn read_outcome(&self) -> ReadOutcome {
        self.outcome
    }

    /// Whether it read back as asked.
    #[must_use]
    pub fn verified(&self) -> bool {
        self.outcome == ReadOutcome::Matched
    }

    /// Why the setting did not read as asked.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref()
    }

    /// Whose failure it is when the read differs.
    #[must_use]
    pub fn whose(&self) -> Option<Cause> {
        self.whose
    }

    /// What the setting read back as when it differs.
    #[must_use]
    pub fn read(&self) -> Option<&ReadValue> {
        self.read.as_ref()
    }

    fn matched() -> Self {
        Self {
            outcome: ReadOutcome::Matched,
            whose: None,
            read: None,
            why: None,
        }
    }

    fn unread(why: String) -> Self {
        Self {
            outcome: ReadOutcome::Unread,
            whose: None,
            read: None,
            why: Some(why),
        }
    }

    fn differs(whose: Cause, read: ReadValue, words: String) -> Self {
        Self {
            outcome: ReadOutcome::Differs,
            whose: Some(whose),
            read: Some(read),
            why: Some(words),
        }
    }
}

enum NotAsSet {
    ReadsBack {
        setting: String,
        value: String,
        now: String,
    },
    NotReadBack {
        setting: String,
        value: String,
        why: ReadFailure,
    },
}

/// Set `setting` to `value` (the device's spelling), then read it back.
///
/// # Errors
///
/// A command that sets it failed. A read that failed, or one that gave
/// another value, is an answer and not an error.
pub fn set_and_read(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<ReadBack, String> {
    let outcome = set_then_read(device_id, setting, value, app, adb).map_err(|e| e.to_string())?;
    Ok(match outcome {
        None => ReadBack::matched(),
        Some(NotAsSet::ReadsBack {
            setting,
            value,
            now,
        }) => {
            let read = ReadValue::word(now.clone());
            let failure = PutFailure::from(NotAsSet::ReadsBack {
                setting,
                value,
                now,
            });
            ReadBack::differs(failure.cause(), read, failure.to_string())
        }
        Some(not @ NotAsSet::NotReadBack { .. }) => {
            ReadBack::unread(PutFailure::from(not).to_string())
        }
    })
}

/// [`set_and_read`], with why it did not read back as `value` as a type.
fn set_then_read(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<Option<NotAsSet>, PutFailure> {
    for c in commands::set(device_id, setting, value, app).map_err(PutFailure::NoCommand)? {
        step(device_id, &c, adb).map_err(PutFailure::Step)?;
    }
    Ok(match read_now(device_id, setting, app, adb) {
        Ok(now) if now == value => None,
        Ok(now) => Some(NotAsSet::ReadsBack {
            setting: setting.to_string(),
            value: value.to_string(),
            now,
        }),
        Err(why) => Some(NotAsSet::NotReadBack {
            setting: setting.to_string(),
            value: value.to_string(),
            why,
        }),
    })
}

/// Set `setting` to `value` (the device's spelling) and read it back.
///
/// # Errors
///
/// A command failed, or the setting does not read back as `value`.
pub fn put(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<(), String> {
    put_typed(device_id, setting, value, app, adb).map_err(|e| e.to_string())
}

fn put_typed(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<(), PutFailure> {
    set_then_read(device_id, setting, value, app, adb)?.map_or(Ok(()), |not| Err(not.into()))
}

/// Put back every change, newest first; one for each that failed.
pub fn restore(device_id: &str, changes: &[EnvChange], adb: Adb<'_>) -> Vec<NotPutBack> {
    changes
        .iter()
        .rev()
        .filter_map(|c| {
            put_typed(device_id, &c.setting, &c.before, c.app.as_deref(), adb)
                .err()
                .map(|why| NotPutBack {
                    setting: c.setting.clone(),
                    before: c.before.clone(),
                    why,
                })
        })
        .collect()
}

#[cfg(test)]
mod tests;

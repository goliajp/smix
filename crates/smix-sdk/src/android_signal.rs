//! Ending an Android app's process with a signal, so that the app reads
//! `REASON_SIGNALED` about itself. A stopped app and a reclaimed one are
//! both recorded as the user's request.
//!
//! Only root may signal another app's process: an emulator whose image has
//! `su`. Nothing here falls back to another way of ending the app.

use smix_adb::exit_info::{ExitRecord, IN_FRONT, SIGNALED, parse_exit_info};
use smix_adb::wait::Deadline;
use smix_adb::{AdbClient, AdbError};
use std::time::{Duration, Instant};

/// SIGKILL's number, and the status its record carries.
const KILL: i32 = 9;
/// `ApplicationExitInfo.REASON_UNKNOWN`.
const UNKNOWN: u32 = 0;
const READ_BACK: Duration = Duration::from_secs(15);

/// The processes that were ended, each with the record the system made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Killed {
    /// One for each pid the signal was sent to.
    pub records: Vec<ExitRecord>,
    /// From the start of the first look for the records to the end of the
    /// last.
    pub took: Duration,
}

/// Why the app was not ended by SIGKILL, or is not known to have been.
#[derive(Debug)]
pub enum NotKilled {
    /// The device gives no root shell. Nothing was sent.
    NoRoot { serial: String, app: String },
    /// The app has no process. Nothing was sent.
    NotRunning { serial: String, app: String },
    /// `pidof` printed something else than pids. Nothing was sent.
    PidsUnread { app: String, said: String },
    /// The dump of the records the app already had is in a shape smix does
    /// not know, so an old one could not be told from the signal's. Nothing
    /// was sent.
    BeforeUnread {
        serial: String,
        app: String,
        why: String,
        dump: String,
    },
    /// A call of adb's failed before the signal. Nothing was sent.
    Unasked(AdbError),
    /// The `kill` of one pid failed, after those in `sent`. Whether the
    /// signal reached that pid is known only from some errors.
    Unsent {
        app: String,
        pid: u32,
        sent: Vec<u32>,
        error: AdbError,
    },
    /// The signal was sent to every pid, and what followed is not what it
    /// does.
    After {
        serial: String,
        app: String,
        sent: Vec<u32>,
        then: Then,
    },
}

/// What was read after the signal was sent.
#[derive(Debug)]
pub enum Then {
    /// A call of adb's failed.
    Unread(AdbError),
    /// The dump of the exit records is in a shape smix does not know.
    RecordUnread { why: String, dump: String },
    /// The system recorded another reason for `other`; `all` has the
    /// record of every pid.
    Otherwise {
        other: ExitRecord,
        all: Vec<ExitRecord>,
    },
    /// The processes are gone, and these have no record.
    NoRecord(Vec<u32>),
    /// These are still running.
    StillRunning(Vec<u32>),
}

impl NotKilled {
    /// The pids SIGKILL is known to have been sent to.
    #[must_use]
    pub fn sent(&self) -> &[u32] {
        match self {
            Self::NoRoot { .. }
            | Self::NotRunning { .. }
            | Self::PidsUnread { .. }
            | Self::BeforeUnread { .. }
            | Self::Unasked(_) => &[],
            Self::Unsent { sent, .. } | Self::After { sent, .. } => sent,
        }
    }
}

impl std::fmt::Display for NotKilled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoot { serial, app } => write!(
                f,
                "{serial} gives no root shell, and only root may send a signal to {app}, so none \
                 was sent and {app} was left as it is. Use an emulator image with Google APIs and \
                 without the Play Store"
            ),
            Self::NotRunning { serial, app } => {
                write!(f, "{app} is not running on {serial}, so no signal was sent")
            }
            Self::PidsUnread { app, said } => {
                write!(f, "`pidof {app}` said {said:?}, so no signal was sent")
            }
            Self::BeforeUnread {
                serial,
                app,
                why,
                dump,
            } => write!(
                f,
                "the exit records {app} already has on {serial} could not be read, so no signal \
                 was sent: {why}\nThe device said:\n{dump}"
            ),
            Self::Unasked(error) => write!(f, "{error}"),
            Self::Unsent {
                app,
                pid,
                sent,
                error,
            } => {
                if never_reached(error) {
                    write!(f, "no signal reached pid {pid} of {app}: {error}")?;
                } else {
                    write!(
                        f,
                        "whether the signal reached pid {pid} of {app} is not known: {error}"
                    )?;
                }
                if sent.is_empty() {
                    Ok(())
                } else {
                    write!(f, "; SIGKILL had been sent to {}", words(sent))
                }
            }
            Self::After {
                serial,
                app,
                sent,
                then,
            } => write!(
                f,
                "SIGKILL was sent to {app} ({}) on {serial}, {then}",
                words(sent)
            ),
        }
    }
}

impl std::fmt::Display for Then {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let within = READ_BACK.as_secs();
        match self {
            Self::Unread(e) => write!(f, "and what became of it could not be read: {e}"),
            Self::RecordUnread { why, dump } => write!(
                f,
                "and its exit record could not be read: {why}\nThe device said:\n{dump}"
            ),
            Self::Otherwise { other, .. } => {
                write!(f, "and the system recorded {}", describe(other))
            }
            Self::NoRecord(pids) => write!(
                f,
                "which is gone, and the system has no exit record of {} {within} s on",
                words(pids)
            ),
            Self::StillRunning(pids) => {
                write!(f, "and {} is still running {within} s on", words(pids))
            }
        }
    }
}

/// Whether a failed `kill` is known to have sent nothing: adb did not
/// start, or the device's own `su` or `kill` refused. An adb that lost the
/// device or was not waited for may have left the signal sent.
fn never_reached(error: &AdbError) -> bool {
    match error {
        AdbError::Spawn(_)
        | AdbError::Refused(_)
        | AdbError::BinaryNotFound
        | AdbError::ProcessesUnread(_)
        | AdbError::NoSdk
        | AdbError::CannotStart(_) => true,
        AdbError::NonZeroExit { stderr, .. } => {
            stderr.contains("su: ") || stderr.contains("kill: ")
        }
        _ => false,
    }
}

/// Send SIGKILL to the app's main process, and give back the record the
/// system made of each pid it was sent to.
///
/// # Errors
///
/// No root shell, no process, or an answer that could not be read, and
/// nothing was sent; a `kill` that failed; or the signal was sent and the
/// system recorded something else, or nothing that could be read.
/// [`NotKilled::sent`] has the pids it is known to have been sent to.
pub async fn kill(adb: &AdbClient, serial: &str, app: &str) -> Result<Killed, NotKilled> {
    let named = || (serial.to_string(), app.to_string());
    if !has_root(adb, serial).await.map_err(NotKilled::Unasked)? {
        let (serial, app) = named();
        return Err(NotKilled::NoRoot { serial, app });
    }
    let pids = adb
        .pidof(serial, app)
        .await
        .map_err(NotKilled::Unasked)?
        .map_err(|said| NotKilled::PidsUnread {
            app: app.to_string(),
            said,
        })?;
    if pids.is_empty() {
        let (serial, app) = named();
        return Err(NotKilled::NotRunning { serial, app });
    }
    // records outlive a reboot and pids are used again, so one that was
    // there before the signal is not the record of it
    let before = adb
        .exit_info_dump(serial, app)
        .await
        .map_err(NotKilled::Unasked)?;
    let before = match parse_exit_info(&before) {
        Ok(records) => records,
        Err(why) => {
            let (serial, app) = named();
            return Err(NotKilled::BeforeUnread {
                serial,
                app,
                why,
                dump: before,
            });
        }
    };
    let mut sent = Vec::new();
    for pid in &pids {
        if let Err(error) = adb.kill_as_root(serial, *pid).await {
            return Err(NotKilled::Unsent {
                app: app.to_string(),
                pid: *pid,
                sent,
                error,
            });
        }
        sent.push(*pid);
    }
    let began = Instant::now();
    match read_back(adb, serial, app, &pids, &before).await {
        Ok(records) => Ok(Killed {
            records,
            took: began.elapsed(),
        }),
        Err(then) => {
            let (serial, app) = named();
            Err(NotKilled::After {
                serial,
                app,
                sent,
                then,
            })
        }
    }
}

/// Whether the device gives a root shell. One whose `su` is missing or
/// refuses gives none; an adb that failed, or an answer that is no uid,
/// has not said.
async fn has_root(adb: &AdbClient, serial: &str) -> Result<bool, AdbError> {
    match adb.root_shell_uid(serial).await {
        Ok(uid) => Ok(uid == 0),
        Err(AdbError::NonZeroExit { stderr, .. }) if stderr.contains("su: ") => Ok(false),
        Err(e) => Err(e),
    }
}

fn words(pids: &[u32]) -> String {
    let all: Vec<String> = pids.iter().map(|p| format!("pid {p}")).collect();
    all.join(", ")
}

/// The record of each pid, once every one has gone and has its record.
async fn read_back(
    adb: &AdbClient,
    serial: &str,
    app: &str,
    pids: &[u32],
    before: &[ExitRecord],
) -> Result<Vec<ExitRecord>, Then> {
    let deadline = Deadline::after(READ_BACK);
    loop {
        let look = deadline.look();
        let mut alive = Vec::new();
        for pid in pids {
            if adb.pid_is_there(serial, *pid).await.map_err(Then::Unread)? {
                alive.push(*pid);
            }
        }
        let dump = adb
            .exit_info_dump(serial, app)
            .await
            .map_err(Then::Unread)?;
        let all = match parse_exit_info(&dump) {
            Ok(all) => all,
            Err(why) => return Err(Then::RecordUnread { why, dump }),
        };
        let found: Vec<ExitRecord> = pids
            .iter()
            .filter_map(|pid| {
                all.iter()
                    .find(|r| r.pid == *pid && !before.contains(r))
                    .cloned()
            })
            .collect();
        // the record is made as UNKNOWN when the process is found dead
        // before the system has heard which signal ended it
        let settled = deadline.passed_by(look) || found.iter().all(|r| r.reason != UNKNOWN);
        if alive.is_empty() && found.len() == pids.len() && settled {
            return match found.iter().find(|r| !killed(r)).cloned() {
                None => Ok(found),
                Some(other) => Err(Then::Otherwise { other, all: found }),
            };
        }
        if deadline.passed_by(look) {
            return Err(if alive.is_empty() {
                Then::NoRecord(
                    pids.iter()
                        .copied()
                        .filter(|p| !found.iter().any(|r| r.pid == *p))
                        .collect(),
                )
            } else {
                Then::StillRunning(alive)
            });
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn killed(r: &ExitRecord) -> bool {
    r.reason == SIGNALED && r.status == KILL
}

/// A record in one line.
#[must_use]
pub fn describe(r: &ExitRecord) -> String {
    format!(
        "pid {}: reason {} ({}), status {}, {} (importance {})",
        r.pid,
        r.reason,
        r.reason_name,
        r.status,
        if r.importance == IN_FRONT {
            "in front"
        } else {
            "not in front"
        },
        r.importance
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsent(error: AdbError) -> String {
        NotKilled::Unsent {
            app: "dev.smix.fixture".into(),
            pid: 7,
            sent: vec![],
            error,
        }
        .to_string()
    }

    #[test]
    fn a_kill_adb_did_not_come_back_from_is_not_said_to_have_missed() {
        let said = unsent(AdbError::TimedOut {
            subcommand: "shell su 0 kill -9 7".into(),
            serial: Some("emulator-5998".into()),
            after: Duration::from_secs(30),
        });
        assert_eq!(
            said,
            "whether the signal reached pid 7 of dev.smix.fixture is not known: adb shell su 0 \
             kill -9 7 did not answer in 30 s on emulator-5998"
        );
    }

    #[test]
    fn an_adb_that_did_not_start_sent_nothing() {
        assert_eq!(
            unsent(AdbError::BinaryNotFound),
            "no signal reached pid 7 of dev.smix.fixture: adb binary not found in PATH; install \
             Android SDK platform-tools"
        );
    }
}

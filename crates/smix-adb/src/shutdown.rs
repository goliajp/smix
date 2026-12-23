//! Blocking Android emulator shutdown during lease reconciliation.

use std::io;
use std::process::{Command, Output};
use std::time::Duration;

use crate::bounded::{KILL_BOUND, SERVER_BOUND, Unfinished, output_within};
use crate::wait::Deadline;
use crate::{AdbClient, AdbError};

/// Whether a stop request was necessary.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// The emulator disappeared after accepting the stop request.
    Stopped,
    /// The initial inventory already showed the emulator was absent.
    AlreadyStopped,
}

/// Why `adb devices` could not say whether an emulator is listed.
#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    /// adb could not be had or started.
    #[error("could not run `adb devices`: {0}")]
    NotRun(io::Error),
    /// adb had not ended when its time was up, and was ended.
    #[error("`adb devices` did not answer in {} s", after.as_secs())]
    TimedOut {
        /// The limit that passed.
        after: Duration,
    },
    /// adb exited in failure, with its words.
    #[error("`adb devices` exited {status}: {stderr}")]
    Exited {
        /// How it exited.
        status: std::process::ExitStatus,
        /// Its standard error, trimmed.
        stderr: String,
    },
    /// The answer is not text.
    #[error("invalid adb inventory: {0}")]
    NotText(std::str::Utf8Error),
    /// The answer is not a device list.
    #[error("{0}")]
    Unread(AdbError),
}

/// Why an emulator was not stopped.
#[derive(Debug, thiserror::Error)]
pub enum StopError {
    /// This adb does not start, in the words of the check that says so.
    #[error("{0}")]
    NoAdb(String),
    /// Whether it runs could not be read before anything was sent.
    #[error("whether {serial} is running is unknown: {why}")]
    NotListed {
        /// The emulator.
        serial: String,
        /// Why the list was not read.
        why: InventoryError,
    },
    /// The caller no longer has permission to send the stop.
    #[error("{0}")]
    NotAuthorized(String),
    /// `adb emu kill` could not be started.
    #[error("could not run adb emu kill: {0}")]
    KillNotRun(io::Error),
    /// `adb emu kill` had not ended when its time was up, and was ended.
    #[error(
        "adb -s {serial} emu kill did not answer in {} s, and whether {serial} took it is \
         unknown",
        after.as_secs()
    )]
    KillTimedOut {
        /// The emulator.
        serial: String,
        /// The limit that passed.
        after: Duration,
    },
    /// `adb emu kill` exited in failure, with adb's words.
    #[error("adb -s {serial} emu kill failed: {stderr}")]
    KillRefused {
        /// The emulator.
        serial: String,
        /// adb's standard error, trimmed.
        stderr: String,
    },
    /// The kill was sent and whether it stopped could not be read.
    #[error("`emu kill` was sent to {serial}, and whether it stopped is unknown: {why}")]
    NotListedAfterKill {
        /// The emulator.
        serial: String,
        /// Why the list was not read.
        why: InventoryError,
    },
    /// adb still listed it when the wait ran out.
    #[error("{serial} was still listed by adb 60 s after `emu kill`")]
    StillListed {
        /// The emulator.
        serial: String,
    },
}

/// Stop an emulator if present and wait for it to leave the server inventory.
///
/// # Errors
///
/// Each place that gives up is its own [`StopError`].
pub fn stop_if_listed(serial: &str) -> Result<Stop, StopError> {
    stop_if_listed_guarded(serial, || None)
}

/// Stop the emulator after checking the caller's permission again, once
/// inventory has established that a stop still needs to be sent.
///
/// # Errors
///
/// Propagates shutdown errors and a refusal from `refusal`.
pub fn stop_if_listed_guarded(
    serial: &str,
    refusal: impl FnOnce() -> Option<String>,
) -> Result<Stop, StopError> {
    if !listed(serial).map_err(|why| StopError::NotListed {
        serial: serial.to_string(),
        why,
    })? {
        return Ok(Stop::AlreadyStopped);
    }
    let mut adb = crate::std_command().map_err(StopError::NoAdb)?;
    if let Some(why) = refusal() {
        return Err(StopError::NotAuthorized(why));
    }
    kill(&mut adb, serial, KILL_BOUND)?;
    let deadline = Deadline::after(Duration::from_secs(60));
    loop {
        let look = deadline.look();
        if !listed(serial).map_err(|why| StopError::NotListedAfterKill {
            serial: serial.to_string(),
            why,
        })? {
            return Ok(Stop::Stopped);
        }
        if deadline.passed_by(look) {
            return Err(StopError::StillListed {
                serial: serial.to_string(),
            });
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn kill(adb: &mut Command, serial: &str, bound: Duration) -> Result<(), StopError> {
    let out =
        output_within(adb.args(["-s", serial, "emu", "kill"]), bound).map_err(|why| match why {
            Unfinished::NotRun(e) => StopError::KillNotRun(e),
            Unfinished::TimedOut { after } => StopError::KillTimedOut {
                serial: serial.to_string(),
                after,
            },
        })?;
    if out.status.success() {
        return Ok(());
    }
    Err(StopError::KillRefused {
        serial: serial.to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    })
}

/// Whether adb lists `serial`, in any state.
///
/// # Errors
///
/// Why `adb devices` gave no list.
pub fn listed(serial: &str) -> Result<bool, InventoryError> {
    let out = crate::std_command()
        .map_err(|why| Unfinished::NotRun(io::Error::other(why)))
        .and_then(|mut cmd| output_within(cmd.arg("devices"), SERVER_BOUND));
    emulator_listed(serial, out)
}

fn emulator_listed(serial: &str, out: Result<Output, Unfinished>) -> Result<bool, InventoryError> {
    let out = out.map_err(|why| match why {
        Unfinished::NotRun(e) => InventoryError::NotRun(e),
        Unfinished::TimedOut { after } => InventoryError::TimedOut { after },
    })?;
    if !out.status.success() {
        return Err(InventoryError::Exited {
            status: out.status,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    let text = std::str::from_utf8(&out.stdout).map_err(InventoryError::NotText)?;
    inventory_contains(serial, text).map_err(InventoryError::Unread)
}

fn inventory_contains(serial: &str, text: &str) -> Result<bool, AdbError> {
    if text.lines().next().map(str::trim) != Some("List of devices attached") {
        return Err(AdbError::Malformed {
            subcommand: "devices".into(),
            detail: "adb inventory is missing its device list header".into(),
        });
    }
    Ok(crate::parse_devices_stdout(text)?
        .iter()
        .any(|device| device.serial == serial))
}

impl AdbClient {
    /// Is this exact serial listed, including offline devices?
    pub async fn serial_is_listed(&self, serial: &str) -> Result<bool, AdbError> {
        let (text, _) = self.run_capture(None, "devices", &[]).await?;
        inventory_contains(serial, &text)
    }

    /// Stop the emulator. Accept a rejected stop only if a fresh inventory
    /// confirms that the device disappeared before the request reached it.
    pub async fn ensure_emulator_stopped(&self, serial: &str) -> Result<(), AdbError> {
        match self.stop_emulator(serial).await {
            Err(error @ AdbError::NonZeroExit { .. }) => {
                if matches!(&error, AdbError::NonZeroExit { subcommand, .. } if subcommand == "emu kill")
                    && matches!(self.serial_is_listed(serial).await, Ok(false))
                {
                    Ok(())
                } else {
                    Err(error)
                }
            }
            result => result,
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn devices(code: i32, stdout: &str) -> Result<std::process::Output, Unfinished> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"adb: cannot connect to daemon".to_vec(),
        })
    }

    #[test]
    fn an_adb_that_did_not_answer_is_not_a_stopped_emulator() {
        let unrun = emulator_listed("emulator-6554", Err(io::Error::other("no adb").into()));
        assert!(
            matches!(&unrun, Err(e @ InventoryError::NotRun(_)) if e.to_string()
                == "could not run `adb devices`: no adb"),
            "expected Err for an adb that did not start, got {unrun:?}"
        );
        let failed = emulator_listed("emulator-6554", devices(1, ""));
        assert!(
            matches!(&failed, Err(e @ InventoryError::Exited { .. }) if e.to_string()
                == "`adb devices` exited exit status: 1: adb: cannot connect to daemon"),
            "expected Err for a non-zero, empty adb devices, got {failed:?}"
        );
        let list = "List of devices attached\nemulator-6556\tdevice\n";
        assert!(matches!(
            emulator_listed("emulator-6554", devices(0, list)),
            Ok(false)
        ));
        assert!(matches!(
            emulator_listed("emulator-6556", devices(0, list)),
            Ok(true)
        ));
    }

    // red when the kill goes back to waiting for as long as adb does
    #[test]
    fn a_kill_the_console_never_answers_ends_at_its_bound_and_ends_its_adb() {
        let dir = tempfile::tempdir().expect("a temp dir is available in tests");
        let wrote = dir.path().join("pid");
        // a busy machine may not have started the shell in 300 ms: only a
        // child that said its pid can be looked for afterwards
        let pid = [300, 3_000, 15_000].into_iter().find_map(|ms| {
            let bound = Duration::from_millis(ms);
            // `sh -c <script> <pid file> -s <serial> emu kill`; the pid is
            // written last, so a pid read back has the arguments beside it
            let mut adb = Command::new("/bin/sh");
            adb.args([
                "-c",
                "echo \"$*\" > \"$0.args\"; echo $$ > \"$0\"; exec sleep 60",
            ])
            .arg(&wrote);
            let began = std::time::Instant::now();
            let ended = kill(&mut adb, "emulator-5984", bound);
            assert!(
                began.elapsed() < bound + Duration::from_secs(20),
                "{ended:?} after {:?}",
                began.elapsed()
            );
            let Err(why @ StopError::KillTimedOut { .. }) = ended else {
                panic!("a console that never answers did not take the kill: {ended:?}");
            };
            assert_eq!(
                why.to_string(),
                format!(
                    "adb -s emulator-5984 emu kill did not answer in {} s, and whether \
                     emulator-5984 took it is unknown",
                    bound.as_secs()
                )
            );
            std::fs::read_to_string(&wrote).ok()?.trim().parse().ok()
        });
        let pid: u32 = pid.expect("the shell started within 15 s");
        let args = std::fs::read_to_string(dir.path().join("pid.args")).expect("written first");
        assert_eq!(args.trim(), "-s emulator-5984 emu kill");
        assert_eq!(
            smix_lease::procinfo::parent(pid),
            Ok(None),
            "its adb was left running"
        );
    }

    #[test]
    fn a_list_that_ran_out_of_time_is_said_so() {
        let ran_out = emulator_listed(
            "emulator-6554",
            Err(Unfinished::TimedOut {
                after: SERVER_BOUND,
            }),
        );
        assert_eq!(
            ran_out.map_err(|e| e.to_string()),
            Err("`adb devices` did not answer in 30 s".into())
        );
    }

    #[test]
    fn partial_or_malformed_inventory_cannot_confirm_absence() {
        for answer in [
            devices(1, "List of devices attached\n"),
            devices(0, ""),
            devices(0, "List of devices attached\nbroken\n"),
        ] {
            assert!(emulator_listed("emulator-6554", answer).is_err());
        }
    }
}

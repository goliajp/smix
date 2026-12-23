use super::*;

/// Why one runner bring-up did not end with a runner, by the step that
/// stopped it. A variant holding a `String` carries the sentence of a
/// step whose own failures are not typed yet.
#[derive(Debug, thiserror::Error)]
pub enum AttemptError {
    /// No runner project was found to build.
    #[error(transparent)]
    Project(#[from] ProjectMissing),
    /// The directory the runner's log and build output go to could not be
    /// made.
    #[error("mkdir .smix/runner: {0}")]
    RunnerDir(#[source] std::io::Error),
    /// The phone is not registered any more, or whether it is could not be
    /// read: it was sent nothing more.
    #[error("{refused}{}", starting(.ended))]
    Refused {
        /// Why it may not be reached.
        refused: smix_lease::reach::Refused,
        /// The `xcodebuild` that was starting a runner there and was ended.
        ended: Option<u32>,
    },
    /// The runner's log file could not be created.
    #[error("create {}: {error}", .path.display())]
    Log {
        /// The log file.
        path: PathBuf,
        /// What creating it said.
        #[source]
        error: std::io::Error,
    },
    /// The log's handle could not be shared with `xcodebuild`'s stderr.
    #[error("clone log handle: {0}")]
    LogHandle(#[source] std::io::Error),
    /// `xcodebuild` could not be started.
    #[error("spawn xcodebuild: {0}")]
    Spawn(#[source] std::io::Error),
    /// `xcodebuild` ended before the runner answered.
    #[error("{}xcodebuild exited early ({status}) — {log}", crash_first(.crash))]
    ExitedEarly {
        /// What a crash report of the app said, when one was written
        /// after the launch.
        crash: Option<String>,
        /// How `xcodebuild` ended.
        status: std::process::ExitStatus,
        /// The end of its log, read for the reason.
        log: String,
    },
    /// `xcodebuild` ended on a phone after the test runner timed out
    /// turning on automation mode.
    #[error(
        "likely: UI Automation is off on {device} (Settings → Developer → Enable UI \
         Automation). The test runner timed out turning on automation mode, which a \
         phone does when that switch is off; turn it on, keep the phone unlocked, and \
         run the same command again.\n\
         xcodebuild said: {said}\n\
         xcodebuild exited early ({status}) — {log}"
    )]
    AutomationModeTimedOut {
        /// The phone.
        device: String,
        /// The test runner's line, as written.
        said: String,
        /// How `xcodebuild` ended.
        status: std::process::ExitStatus,
        /// The end of its log.
        log: String,
    },
    /// The device waited on something before it would run the build.
    #[error(
        "the device never became ready, so the runner never started: {blocked}\n\
         xcodebuild waits for this rather than failing, so it sat for \
         {timeout_secs}s — sent SIGINT. Clear it and run the same command again."
    )]
    DeviceNotReady {
        /// What the device asked for, in `xcodebuild`'s words.
        blocked: String,
        /// How long it was waited on.
        timeout_secs: u64,
    },
    /// The runner and this CLI share no wire schema.
    #[error(
        "no wire schema in common: this CLI speaks {ours:?} and the \
         running SmixRunner speaks {theirs:?}. Nothing they could say \
         to each other would mean the same thing. Fix: \
         `smix runner install --force` to re-extract the runner \
         sources this CLI ships with, then retry `smix runner up`."
    )]
    NoCommonWire {
        /// The schemas this CLI speaks.
        ours: &'static [u32],
        /// The schemas the runner said it speaks.
        theirs: Vec<u32>,
    },
    /// The runner reports a version other than this CLI's.
    #[error(
        "runner version mismatch: CLI is v{cli} but the \
         running SmixRunner reports v{runner}. This means the on-disk \
         runner project used by xcodebuild is out of sync with the \
         installed CLI — the v1.0.4-v1.0.9 distribution gap the \
         v1.0.10 auto-sync closes. Fix: `smix runner install --force` \
         to re-extract the embedded runner sources, then retry \
         `smix runner up`. If you're using an explicit \
         --runner-project / $SMIX_RUNNER_PROJECT, either update \
         that path to a v{cli} runner or drop the override."
    )]
    VersionMismatch {
        /// This CLI's version.
        cli: &'static str,
        /// The version the runner reports.
        runner: String,
    },
    /// A runner that never became healthy was stopped and could not be
    /// reaped.
    #[error(
        "the runner (pid {pid}) never became healthy within {timeout_secs}s and \
         was stopped, but reaping it failed: {error}"
    )]
    NotReaped {
        /// The `xcodebuild` process.
        pid: u32,
        /// How long it was waited on.
        timeout_secs: u64,
        /// What reaping it said.
        #[source]
        error: std::io::Error,
    },
    /// A row of the device's ledger could not be written; the sentence.
    #[error("{0}")]
    Ledger(String),
    /// Another device was recorded on the port while this runner was
    /// starting, and this one was stopped again; the sentence.
    #[error("{0}")]
    PortRecordedForAnother(String),
    /// A runner could not be stopped; the sentence.
    #[error("{0}")]
    Stop(String),
    /// The port forwarder to a phone did not start or stop; the sentence.
    #[error("{0}")]
    Forwarder(String),
    /// The attempt failed and the forwarder it started was then stopped,
    /// or could not be; both sentences.
    #[error("{attempt}\n{}", either(.forwarder))]
    ForwarderAfter {
        /// Why the attempt failed.
        attempt: Box<AttemptError>,
        /// What stopping the forwarder said, or why it was left running.
        forwarder: Result<String, String>,
    },
    /// The attempt failed after its runner was up and recorded, and what
    /// that leaves on the device; judged as `error` is.
    #[error("{error}{left}")]
    Left {
        /// The failure's own words and type.
        error: Box<AttemptError>,
        /// What the attempt leaves on the device.
        left: crate::left::Left,
    },
}

impl AttemptError {
    /// `xcodebuild` ended before the runner answered, judged from its log
    /// `log`: on a phone, by what the phone said; otherwise by the app's
    /// crash report `crash` finds.
    pub(crate) fn exited(
        log: &Path,
        status: std::process::ExitStatus,
        udid: &str,
        target: RunnerTarget<'_>,
        crash: impl FnOnce() -> Option<String>,
    ) -> Self {
        let tail = crate::runner_log::early_exit(log, 25, udid);
        let text = match target {
            RunnerTarget::Physical { .. } => std::fs::read_to_string(log).unwrap_or_default(),
            // a simulator has no such switch, and its failures are read as before
            RunnerTarget::Simulator => String::new(),
        };
        if let Some(said) = crate::device_build_log::automation_mode_timed_out(&text) {
            return AttemptError::AutomationModeTimedOut {
                device: udid.to_string(),
                said: said.to_string(),
                status,
                log: tail,
            };
        }
        AttemptError::ExitedEarly {
            crash: crash(),
            status,
            log: tail,
        }
    }
}

fn either(said: &Result<String, String>) -> &str {
    match said {
        Ok(said) | Err(said) => said,
    }
}

fn starting(ended: &Option<u32>) -> String {
    ended.map_or_else(String::new, |pid| {
        format!(
            "\nxcodebuild (pid {pid}), which was starting the runner there, was ended. What it \
             had installed or started on the phone by then was left as it was."
        )
    })
}

fn crash_first(crash: &Option<String>) -> String {
    crash
        .as_ref()
        .map(|why| format!("{why}\n\n"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    fn io() -> std::io::Error {
        std::io::Error::from(std::io::ErrorKind::PermissionDenied)
    }

    #[test]
    fn an_attempt_that_failed_keeps_its_words_whichever_step_stopped_it() {
        let e = io().to_string();
        let status = std::process::ExitStatus::from_raw(256);
        let rows = [
            (
                AttemptError::RunnerDir(io()),
                format!("mkdir .smix/runner: {e}"),
            ),
            (
                AttemptError::Log {
                    path: PathBuf::from("/r/runner-U.log"),
                    error: io(),
                },
                format!("create /r/runner-U.log: {e}"),
            ),
            (
                AttemptError::LogHandle(io()),
                format!("clone log handle: {e}"),
            ),
            (AttemptError::Spawn(io()), format!("spawn xcodebuild: {e}")),
            (
                AttemptError::ExitedEarly {
                    crash: None,
                    status,
                    log: "tail".into(),
                },
                format!("xcodebuild exited early ({status}) — tail"),
            ),
            (
                AttemptError::ExitedEarly {
                    crash: Some("it crashed".into()),
                    status,
                    log: "tail".into(),
                },
                format!("it crashed\n\nxcodebuild exited early ({status}) — tail"),
            ),
            (
                AttemptError::DeviceNotReady {
                    blocked: "Unlock it".into(),
                    timeout_secs: 9,
                },
                "the device never became ready, so the runner never started: Unlock it\n\
                 xcodebuild waits for this rather than failing, so it sat for 9s — sent \
                 SIGINT. Clear it and run the same command again."
                    .into(),
            ),
            (
                AttemptError::AutomationModeTimedOut {
                    device: "P".into(),
                    said: "line".into(),
                    status,
                    log: "tail".into(),
                },
                format!(
                    "likely: UI Automation is off on P (Settings → Developer → Enable UI \
                     Automation). The test runner timed out turning on automation mode, which \
                     a phone does when that switch is off; turn it on, keep the phone \
                     unlocked, and run the same command again.\nxcodebuild said: line\n\
                     xcodebuild exited early ({status}) — tail"
                ),
            ),
            (
                AttemptError::NoCommonWire {
                    ours: &[1, 2],
                    theirs: vec![3],
                },
                "no wire schema in common: this CLI speaks [1, 2] and the running SmixRunner \
                 speaks [3]. Nothing they could say to each other would mean the same thing. \
                 Fix: `smix runner install --force` to re-extract the runner sources this CLI \
                 ships with, then retry `smix runner up`."
                    .into(),
            ),
            (
                AttemptError::VersionMismatch {
                    cli: "2.0.0",
                    runner: "1.0.0".into(),
                },
                "runner version mismatch: CLI is v2.0.0 but the running SmixRunner reports \
                 v1.0.0. This means the on-disk runner project used by xcodebuild is out of \
                 sync with the installed CLI — the v1.0.4-v1.0.9 distribution gap the v1.0.10 \
                 auto-sync closes. Fix: `smix runner install --force` to re-extract the \
                 embedded runner sources, then retry `smix runner up`. If you're using an \
                 explicit --runner-project / $SMIX_RUNNER_PROJECT, either update that path to \
                 a v2.0.0 runner or drop the override."
                    .into(),
            ),
            (
                AttemptError::NotReaped {
                    pid: 7,
                    timeout_secs: 9,
                    error: io(),
                },
                format!(
                    "the runner (pid 7) never became healthy within 9s and was stopped, but \
                     reaping it failed: {e}"
                ),
            ),
            (AttemptError::Ledger("l".into()), "l".into()),
            (AttemptError::PortRecordedForAnother("p".into()), "p".into()),
            (AttemptError::Stop("s".into()), "s".into()),
            (AttemptError::Forwarder("f".into()), "f".into()),
            (
                AttemptError::ForwarderAfter {
                    attempt: Box::new(AttemptError::Stop("s".into())),
                    forwarder: Ok("stopped".into()),
                },
                "s\nstopped".into(),
            ),
            (
                AttemptError::ForwarderAfter {
                    attempt: Box::new(AttemptError::Stop("s".into())),
                    forwarder: Err("left".into()),
                },
                "s\nleft".into(),
            ),
            (
                AttemptError::Left {
                    error: Box::new(AttemptError::Ledger("l".into())),
                    left: crate::left::Left::SupervisorUnrecorded {
                        udid: "U".into(),
                        port: 1,
                        sup_pid: 2,
                    },
                },
                "l\nLeft on U: the runner this command started, recorded on port 1, and its \
                 supervisor pid 2, which no row records (smix runner down --device U stops \
                 the runner)"
                    .into(),
            ),
        ];
        let mut read = 0;
        for (error, said) in rows {
            assert_eq!(error.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 18);
    }

    const AUTOMATION_MODE: &str = include_str!("../../../tests/data/automation-mode-timed-out.txt");

    fn exited_on(target: RunnerTarget<'_>) -> AttemptError {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runner.log");
        std::fs::write(&log, AUTOMATION_MODE).unwrap();
        let status = std::process::ExitStatus::from_raw(65 << 8);
        AttemptError::exited(&log, status, "00008999-000A11C0FFEE003E", target, || None)
    }

    #[test]
    fn a_phone_that_timed_out_turning_on_automation_mode_names_the_switch_as_likely() {
        let phone = RunnerTarget::Physical {
            team: "ZZTEAM0002",
            bundle_prefix: None,
        };
        let e = exited_on(phone);
        assert!(
            matches!(e, AttemptError::AutomationModeTimedOut { .. }),
            "{e:?}"
        );
        let said = e.to_string();
        assert!(
            said.starts_with(
                "likely: UI Automation is off on 00008999-000A11C0FFEE003E (Settings → \
                 Developer → Enable UI Automation)."
            ),
            "{said}"
        );
        let line = "xcodebuild said: The test runner failed to initialize for UI testing. \
                    (Underlying Error: Timed out while enabling automation mode.)\n";
        assert_eq!(said.matches(line).count(), 1, "{said}");
        assert!(
            said.contains("xcodebuild exited early (exit status: 65)"),
            "{said}"
        );
    }

    #[test]
    fn a_simulator_whose_log_says_the_same_is_read_as_before() {
        let e = exited_on(RunnerTarget::Simulator);
        assert!(
            matches!(e, AttemptError::ExitedEarly { crash: None, .. }),
            "{e:?}"
        );
        assert!(!e.to_string().contains("UI Automation is off"), "{e}");
    }
}

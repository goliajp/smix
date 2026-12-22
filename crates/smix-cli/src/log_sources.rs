//! Signal sources a `smix run` reads beside `--metro-log-url`.

use crate::metro_config::MetroLog;
use crate::not_for_this_kind::Typed;
use std::path::PathBuf;

#[derive(clap::Args, Debug, Clone, Default)]
pub struct LogSources {
    /// Read the app's own log on the device as a signal source: the iOS
    /// unified log for the app's subsystem (its bundle id), or Android's
    /// logcat for the app's uid — live, from the start of the run, so
    /// `expect: { signal }` matches a line the app writes after the step
    /// begins. Needs `--device`.
    #[arg(long = "app-log", default_value_t = false)]
    pub app_log: bool,
    /// Tail this regular file as a signal source too (repeatable), beside the app's
    /// log and `--metro-log-url`: a dev server's log, say. Every source
    /// feeds the same `expect: { signal }`.
    #[arg(long = "log-file")]
    pub log_files: Vec<PathBuf>,
}

impl LogSources {
    /// The flags that give a child `smix run` these sources: each child
    /// reads the app log of its own device and tails the same files.
    pub(crate) fn flags(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if self.app_log {
            flags.push("--app-log".to_string());
        }
        for file in &self.log_files {
            flags.push("--log-file".into());
            flags.push(file.display().to_string());
        }
        flags
    }

    /// A source typed for a run that cannot read it, refused before
    /// anything runs.
    pub(crate) fn refuse_for(&self, device: Option<&str>) -> Result<(), crate::CliError> {
        self.refuse_unless_files()?;
        self.refuse_app_log_for(device)
    }

    /// `--log-file` naming what is there and is not a regular file: a tail
    /// seeks to the file's end, and only a regular file has one. A file
    /// that is not there yet is tailed once it is.
    fn refuse_unless_files(&self) -> Result<(), crate::CliError> {
        for path in &self.log_files {
            let Ok(found) = std::fs::metadata(path) else {
                continue;
            };
            if !found.is_file() {
                return Err(crate::CliError::not_for_this_kind(
                    Typed::RunLogFile,
                    format!(
                        "--log-file tails a regular file from its end, and {} is {}\nInstead: \
                         write the log to a regular file and name that; it need not exist yet",
                        path.display(),
                        kind_of(found.file_type())
                    ),
                ));
            }
        }
        Ok(())
    }

    /// `--app-log` typed for a physical iPhone or iPad. The run reads an
    /// iOS app's log with `simctl spawn`, which reaches only a simulator,
    /// so a phone is refused before anything runs whatever `sim log` can
    /// do there; only the words for why and what instead are the platform
    /// table's. Refused here, a run does not go on to report every
    /// `expect: signal` as a line never seen.
    fn refuse_app_log_for(&self, device: Option<&str>) -> Result<(), crate::CliError> {
        use smix_sdk::device_control::Availability;
        use smix_simctl::registry::DeviceKind;

        let Some(device) = device.filter(|_| self.app_log) else {
            return Ok(());
        };
        match crate::device_kind_of(device) {
            DeviceKind::PhysicalIos => {}
            DeviceKind::Simulator | DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
                return Ok(());
            }
        }
        let said = match crate::sim_log::refusal_cell(DeviceKind::PhysicalIos) {
            Availability::RefusedByName { why, instead, .. } => {
                format!("{why}\nInstead: {instead}")
            }
            Availability::Works => format!(
                "the run reads an iOS app's log with `simctl spawn`, which reaches only a \
                 simulator\nInstead: read it with `smix sim log --device {device}`"
            ),
        };
        Err(crate::CliError::not_for_this_kind(
            Typed::RunAppLog,
            format!(
                "--app-log reads the app's own log on its device, and {device} is a physical \
                 iPhone or iPad: {said}"
            ),
        ))
    }
}

/// `--metro-log-url` reading this process's own standard input.
pub(crate) fn is_own_input(url: &str) -> bool {
    url == "-" || url.starts_with("stdin://")
}

/// Why `smix run --host … --metro-log-url -` cannot read this command's
/// input over there. What is sent there arrives as a pipe whatever it is
/// here: a file's old lines would count as this run's, and the lines added
/// to it later would never be sent.
pub(crate) fn not_a_pipe_for_another_machine(metro: &MetroLog) -> Option<String> {
    use std::io::IsTerminal;
    use std::os::fd::AsFd;
    if !metro.url.as_deref().is_some_and(is_own_input) {
        return None;
    }
    let refused = |why| Some(format!("{} -: {why}", metro.named()));
    let input = std::io::stdin();
    if input.is_terminal() {
        return refused(
            "standard input is a terminal with nothing piped in; pipe the log into this command",
        );
    }
    let copy = input.as_fd().try_clone_to_owned().map(std::fs::File::from);
    if !copy
        .and_then(|f| f.metadata())
        .is_ok_and(|found| found.is_file())
    {
        return None;
    }
    refused(
        "standard input is a regular file, which a run on this machine reads from its end as it \
         grows, and another machine would be sent from its start; pipe the new lines in (`tail \
         -n 0 -F <file> | smix run …`)",
    )
}

/// `--metro-log-url file://<path>` naming what is there and is not a
/// regular file, refused as `--log-file` is: a fifo nobody writes to held
/// the run open after it had answered. `-` and `stdin://` read this
/// process's own input and are not looked at.
pub(crate) fn refuse_metro_file(metro: &MetroLog) -> Result<(), crate::CliError> {
    let url = metro.url.as_deref();
    let Some(path) = url.and_then(|u| u.strip_prefix("file://")) else {
        return Ok(());
    };
    match std::fs::metadata(path) {
        Ok(found) if !found.is_file() => Err(crate::CliError::not_for_this_kind(
            Typed::RunMetroLogFile,
            format!(
                "{} file:// tails a regular file from its end, and {path} is {}\n\
                 Instead: write the log to a regular file and name that; it need not exist yet",
                metro.named(),
                kind_of(found.file_type())
            ),
        )),
        _ => Ok(()),
    }
}

fn kind_of(found: std::fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    if found.is_dir() {
        "a directory"
    } else if found.is_fifo() {
        "a fifo (a named pipe)"
    } else if found.is_socket() {
        "a socket"
    } else {
        "a device"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Line {
        #[command(flatten)]
        sources: LogSources,
    }

    fn read_back(sources: &LogSources) -> LogSources {
        let line = std::iter::once("run".to_string()).chain(sources.flags());
        Line::try_parse_from(line).expect("the flags parse").sources
    }

    #[test]
    fn the_flags_of_a_child_run_read_back_as_the_same_sources() {
        for sources in [
            LogSources::default(),
            LogSources {
                app_log: true,
                log_files: Vec::new(),
            },
            LogSources {
                app_log: true,
                log_files: vec!["metro.log".into(), "dir with space/api.log".into()],
            },
        ] {
            let back = read_back(&sources);
            assert_eq!(back.app_log, sources.app_log, "{:?}", sources.flags());
            assert_eq!(back.log_files, sources.log_files, "{:?}", sources.flags());
        }
    }
}

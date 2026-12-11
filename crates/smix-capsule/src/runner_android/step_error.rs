//! The errors of the steps of an Android runner's bring-up that are more
//! than one call: its APK, its instrumentation, and what a bring-up that
//! started something took back.

use std::path::PathBuf;

use crate::holder_gate::DownError;

pub use super::not_recorded::{Abandoned, Unwritable};

/// Why the runner's APK could not be had.
#[derive(Debug)]
pub enum ApkError {
    /// The checkout's APK was built and could not be read or marked current.
    NotMarked {
        /// The APK.
        apk: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// Neither HOME nor XDG_DATA_HOME is set.
    NoMachineDir,
    /// The shipped runner project could not be extracted.
    Sources {
        /// The machine directory it goes under.
        machine: PathBuf,
        /// What became of the extraction.
        error: smix_runner_sources::ExtractError,
    },
    /// The build lock of the runner project could not be opened.
    LockNotOpened {
        /// The lock file.
        path: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// Waiting for another smix's build lock failed.
    LockNotWaited {
        /// The lock file.
        path: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// The build did not give an APK.
    Build(BuildError),
}

impl std::fmt::Display for ApkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApkError::NotMarked { apk, error } => {
                write!(f, "could not read or mark {}: {error}", apk.display())
            }
            ApkError::NoMachineDir => f.write_str(
                "no HOME or XDG_DATA_HOME, so there is nowhere to install the \
                        Android runner project",
            ),
            ApkError::Sources { machine, error } => write!(
                f,
                "extracting the Android runner project under {}: {error}",
                machine.display()
            ),
            ApkError::LockNotOpened { path, error } => {
                write!(f, "opening {}: {error}", path.display())
            }
            ApkError::LockNotWaited { path, error } => {
                write!(f, "waiting for {}: {error}", path.display())
            }
            ApkError::Build(e) => write!(f, "{e}"),
        }
    }
}

/// Why gradle did not build the runner's APK.
#[derive(Debug)]
pub enum BuildError {
    /// No Android SDK in any place smix looks; the places looked in.
    NoSdk {
        /// Each place, and where it came from.
        looked: Vec<(PathBuf, smix_adb::AdbSource)>,
    },
    /// `./gradlew` could not be started.
    NotStarted {
        /// The runner project.
        tree: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// gradle ended the build in failure, in its own words.
    Failed {
        /// The runner project.
        tree: PathBuf,
        /// The last lines gradle wrote to stdout.
        tail: String,
        /// What it wrote to stderr, trimmed.
        stderr: String,
    },
    /// gradle reported success and wrote no APK.
    NoApk {
        /// Where the APK should be.
        apk: PathBuf,
    },
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::NoSdk { looked } => f.write_str(&super::no_sdk(looked)),
            BuildError::NotStarted { tree, error } => write!(
                f,
                "the Android runner needs a build and ./gradlew could not start: {error}\n\
                 Its project is at {} — an Android SDK is required, the same way the \
                 iOS runner requires Xcode.",
                tree.display()
            ),
            BuildError::Failed { tree, tail, stderr } => write!(
                f,
                "building the Android runner failed in {}:\n{}\n{}",
                tree.display(),
                tail,
                stderr
            ),
            BuildError::NoApk { apk } => write!(
                f,
                "the gradle build reported success but produced no APK at {}",
                apk.display()
            ),
        }
    }
}

/// Why the instrumentation was not started and recorded.
#[derive(Debug)]
pub enum StartError {
    /// The log directory could not be made.
    LogDir {
        /// The directory.
        dir: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// The log file could not be made.
    Log {
        /// The file.
        path: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// The log file's handle could not be shared with the instrumentation.
    LogHandle(std::io::Error),
    /// `adb shell am instrument` could not be started.
    Spawn(std::io::Error),
    /// The process just started ended before it could be recorded in the
    /// device's ledger; its log says why, as for an instrumentation that
    /// ended before it answered.
    Exited {
        /// The host port.
        port: u16,
        /// The cause its log names.
        because: super::EndedBecause,
        /// The last lines of its log.
        tail: String,
        /// What became of it on the host and on the device.
        abandoned: Abandoned,
    },
    /// The device's ledger could not be written; the runner was stopped.
    Unwritable {
        /// Why the ledger was not written.
        error: Unwritable,
        /// What became of the runner on the host and on the device.
        abandoned: Abandoned,
    },
    /// The process table did not say who the runner just started is; the
    /// runner was stopped.
    Unreadable {
        /// What the process table said.
        error: smix_lease::procinfo::ProcUnreadable,
        /// What became of the runner on the host and on the device.
        abandoned: Abandoned,
    },
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::LogDir { dir, error } => write!(f, "create {dir:?}: {error}"),
            StartError::Log { path, error } => write!(f, "create {path:?}: {error}"),
            StartError::LogHandle(e) => write!(f, "{e}"),
            StartError::Spawn(e) => write!(f, "adb shell am instrument: {e}"),
            StartError::Exited {
                port,
                because,
                tail,
                abandoned,
            } => abandoned.exited(f, *port, *because, tail),
            StartError::Unwritable { error, abandoned } => write!(
                f,
                "the runner could not be recorded in the device ledger: {error}{abandoned}"
            ),
            StartError::Unreadable { error, abandoned } => write!(
                f,
                "the runner could not be recorded in the device ledger: pid {} could not be \
                 recorded in the ledger: {error}{abandoned}",
                abandoned.pid
            ),
        }
    }
}

/// Why a runner already answering is behind the device: the platform says
/// one app is in front and the runner does not see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewBehind {
    /// The runner sees no windows at all.
    NoWindows {
        /// The package the device says is resumed.
        foreground: String,
    },
    /// The runner sees other windows.
    Elsewhere {
        /// The package the device says is resumed.
        foreground: String,
        /// The packages of the windows the runner sees.
        seen: Vec<String>,
    },
}

impl std::fmt::Display for ViewBehind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewBehind::NoWindows { foreground } => write!(
                f,
                "the runner sees no windows at all while {foreground} is \
                 resumed on the device. Its HTTP server answers and its \
                 accessibility connection does not — every tree it serves would \
                 be empty"
            ),
            ViewBehind::Elsewhere { foreground, seen } => write!(
                f,
                "the runner does not see the app that is in front. \
                 {foreground} is resumed on the device; the runner's windows \
                 are {}. Its accessibility connection is behind the device — every \
                 tree it serves describes a screen nobody is looking at",
                seen.join(", ")
            ),
        }
    }
}

/// What a bring-up that ended without a runner took back of what it
/// started, said after the failure.
#[derive(Debug)]
pub struct TakenBack {
    /// The device.
    pub serial: String,
    /// What was taken back, or what was left.
    pub verdict: Result<String, DownError>,
    /// Whether the ledger row was dropped when nothing was left.
    pub rows: Result<(), String>,
}

impl std::fmt::Display for TakenBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.verdict {
            Ok(said) => f.write_str(said)?,
            Err(e) => write!(f, "{e}")?,
        }
        match &self.rows {
            Ok(()) => Ok(()),
            Err(e) => write!(
                f,
                "\nThe ledger row for {} was not dropped: {e}",
                self.serial
            ),
        }
    }
}

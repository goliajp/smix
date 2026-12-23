//! Why an Android runner was not brought up: which step stopped, with what
//! it knew.

use std::process::ExitStatus;

use smix_adb::NoAnswer;
use smix_adb::screen_state::ScreenState;

use super::{ApkError, EndedBecause, StartError, TakenBack, ViewBehind};
pub use crate::android_no_app_screen::{NoAppScreen, no_app_screen};
use crate::app_unsettled::AppUnsettled;
use crate::holder_gate::DownError;

/// Why `runner up` on an Android device did not bring a runner up.
#[derive(Debug)]
pub enum AndroidUpError {
    /// The adb of this machine does not start; the sentence says why.
    Adb(String),
    /// adb lists no ready device by this serial.
    NotListed {
        /// The serial asked for.
        serial: String,
    },
    /// adb gave no list, so did not say which devices are ready.
    ListNotRead {
        /// The serial asked for.
        serial: String,
        /// What became of `adb devices`.
        error: smix_adb::AdbError,
    },
    /// The emulator is not smix's to drive.
    Fenced(crate::device_fence::Refused),
    /// This machine has no place for device ledgers; the sentence.
    NoLedgers(String),
    /// Somebody else's run is on the device, or whose it is did not read.
    Held(DownError),
    /// The runner's APK could not be had.
    Apk(ApkError),
    /// The app named with `--app` could not be put in front.
    App(AppUnsettled),
    /// A runner already answering, with a window of another package in
    /// front of the app.
    Covered {
        /// The host port.
        port: u16,
        /// What is in front, in words.
        why: String,
    },
    /// A runner already answering, with only system UI readable.
    Unsettled {
        /// The host port.
        port: u16,
        /// The device.
        serial: String,
        /// What was read, in words.
        why: String,
        /// Whether the lock screen is showing; `None` when not read.
        keyguard_showing: Option<bool>,
    },
    /// A runner already answering whose view is behind the device's.
    Behind {
        /// The host port.
        port: u16,
        /// The device.
        serial: String,
        /// What the runner sees and the device says.
        view: ViewBehind,
    },
    /// The runner answering before this command was not stopped.
    NotReplaced {
        /// The device.
        serial: String,
        /// The host port.
        port: u16,
        /// What became of `am force-stop`.
        error: NoAnswer,
    },
    /// The runner's APK was not installed.
    Install(smix_adb::InstallError),
    /// The host port was not forwarded.
    Forward {
        /// The device.
        serial: String,
        /// What became of `adb forward`.
        error: smix_adb::ForwardError,
    },
    /// The instrumentation was not started and recorded.
    Start(StartError),
    /// The instrumentation ended before the runner answered `/health`.
    Ended {
        /// The host port.
        port: u16,
        /// How `am instrument -w` ended.
        status: ExitStatus,
        /// The cause its log names.
        because: EndedBecause,
        /// The last lines of its log.
        tail: String,
    },
    /// The runner did not answer `/health` in the time given.
    NotHealthy {
        /// The time given, in seconds.
        secs: u64,
        /// The cause the instrumentation's log names.
        because: EndedBecause,
        /// The last lines of its log.
        tail: String,
    },
    /// The runner answered and its automation sees no application.
    NoApp {
        /// The host port.
        port: u16,
        /// The device.
        serial: String,
        /// What the runner's windows were, in words.
        why: String,
        /// What the device said about its screen.
        screen: ScreenState,
    },
    /// A failure after the instrumentation was started, with what the
    /// bring-up took back.
    TakenBack {
        /// The failure.
        error: Box<AndroidUpError>,
        /// What was taken back.
        back: TakenBack,
    },
}

impl std::fmt::Display for AndroidUpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use AndroidUpError as E;
        match self {
            E::Adb(said) | E::NoLedgers(said) => f.write_str(said),
            E::NotListed { serial } => write!(
                f,
                "adb has no ready device {serial:?}. Start the emulator with `smix \
                 sim boot --device <alias>`, or pass the serial of a running one."
            ),
            E::ListNotRead { serial, error } => write!(
                f,
                "whether {serial} is ready could not be read: {error}. Nothing was installed or \
                 started on it. Run the command again once `adb devices` answers."
            ),
            E::Fenced(e) => write!(f, "{e}"),
            E::Held(e) => write!(f, "{e}"),
            E::Apk(e) => write!(f, "{e}"),
            E::App(e) => write!(f, "{e}"),
            E::Covered { port, why } => write!(f, "port {port} answers /health, but {why}."),
            E::Unsettled {
                port,
                serial,
                why,
                keyguard_showing,
            } => f.write_str(&crate::android_screen_state::unsettled_refusal(
                *port,
                serial,
                why,
                *keyguard_showing,
            )),
            E::Behind { port, serial, view } => write!(
                f,
                "port {port} answers /health, but {view}.\n\n\
                 Bring it back in place:\n  \
                 smix runner up --device {serial} --platform android --force"
            ),
            E::NotReplaced {
                serial,
                port,
                error,
            } => write!(
                f,
                "the runner being replaced was not stopped: {error}\nStill on {serial}: the \
                 runner that answered on host port {port} before this command, which \
                 installed, forwarded and recorded nothing. `smix runner down --device \
                 {serial}` stops that runner."
            ),
            E::Install(e) => write!(f, "{e}"),
            E::Forward { serial, error } => write!(
                f,
                "{error}\nNothing was started on {serial}. The runner's package this command \
                 installed stays there."
            ),
            E::Start(e) => write!(f, "{e}"),
            E::Ended {
                port,
                status,
                because,
                tail,
            } => ended(f, &status.to_string(), *port, because, tail),
            E::NotHealthy {
                secs,
                because,
                tail,
            } => write!(
                f,
                "runner did not become healthy within {secs}s.{}\nLog tail:\n{tail}",
                said(because)
            ),
            E::NoApp {
                port,
                serial,
                why,
                screen,
            } => f.write_str(&crate::android_screen_state::no_app_refusal(
                *port,
                serial,
                why,
                screen.clone(),
            )),
            E::TakenBack { error, back } => write!(f, "{error}\n{back}"),
        }
    }
}

impl std::error::Error for AndroidUpError {}

/// An instrumentation that ended before it answered `/health`: how it
/// ended, the cause its log names, and the log's tail.
pub(super) fn ended(
    f: &mut std::fmt::Formatter<'_>,
    how: &str,
    port: u16,
    because: &EndedBecause,
    tail: &str,
) -> std::fmt::Result {
    write!(
        f,
        "the runner's instrumentation ended ({how}) before it answered /health on {port}.{}\n\
         Log tail:\n{tail}",
        said(because)
    )
}

/// The cause a log names, as the sentence carries it after a space.
fn said(because: &EndedBecause) -> String {
    because
        .says()
        .map(|why| format!(" {why}"))
        .unwrap_or_default()
}

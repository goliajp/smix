//! The places of a runner already answering, of the instrumentation and of
//! the screen behind a runner that sees no app.

use super::*;
use smix_adb::screen_state::ScreenState;
use smix_capsule::runner_android::{Abandoned, Unwritable};

pub(super) fn cases() -> Vec<(&'static str, AndroidUpError, bool, Cause)> {
    use AndroidUpError as E;
    use smix_adb::Wakefulness::{Asleep, Awake};
    let aw = Some(Awake);
    vec![
        (
            "covered",
            E::Covered {
                port: 28080,
                why: "a window of x holds the focus".into(),
            },
            true,
            Cause::Device,
        ),
        (
            "unsettled, locked",
            E::Unsettled {
                port: 28080,
                serial: serial(),
                why: "only system UI".into(),
                keyguard_showing: Some(true),
            },
            true,
            Cause::Device,
        ),
        (
            "unsettled, read unlocked",
            E::Unsettled {
                port: 28080,
                serial: serial(),
                why: "only system UI".into(),
                keyguard_showing: Some(false),
            },
            true,
            Cause::Unknown,
        ),
        (
            "unsettled, not known locked",
            E::Unsettled {
                port: 28080,
                serial: serial(),
                why: "only system UI".into(),
                keyguard_showing: None,
            },
            true,
            Cause::Unknown,
        ),
        (
            "no windows",
            E::Behind {
                port: 28080,
                serial: serial(),
                view: ViewBehind::NoWindows { foreground: name() },
            },
            true,
            Cause::Smix,
        ),
        (
            "another app",
            E::Behind {
                port: 28080,
                serial: serial(),
                view: ViewBehind::Elsewhere {
                    foreground: name(),
                    seen: vec!["x".into()],
                },
            },
            true,
            Cause::Smix,
        ),
        (
            "replaced, adb not run",
            E::NotReplaced {
                serial: serial(),
                port: 28080,
                error: not_run(),
            },
            true,
            Cause::Host,
        ),
        (
            "install, adb not run",
            E::Install(InstallError::NotRun(io())),
            true,
            Cause::Host,
        ),
        (
            "install, adb silent",
            E::Install(InstallError::TimedOut {
                after: std::time::Duration::from_secs(600),
            }),
            true,
            Cause::Host,
        ),
        (
            "forward, adb silent",
            E::Forward {
                serial: serial(),
                error: ForwardError::TimedOut {
                    host: "tcp:1".into(),
                    device: "tcp:2".into(),
                    after: std::time::Duration::from_secs(30),
                },
            },
            true,
            Cause::Host,
        ),
        (
            "forward, adb not run",
            E::Forward {
                serial: serial(),
                error: ForwardError::NotRun(io()),
            },
            true,
            Cause::Host,
        ),
        (
            "log file",
            E::Start(StartError::Log {
                path: PathBuf::from("l"),
                error: io(),
            }),
            true,
            Cause::Host,
        ),
        (
            "log handle",
            E::Start(StartError::LogHandle(io())),
            true,
            Cause::Host,
        ),
        (
            "am instrument not run",
            E::Start(StartError::Spawn(io())),
            true,
            Cause::Host,
        ),
        (
            "record_or_abandon (exited, not attached)",
            E::Start(StartError::Exited {
                port: 28080,
                because: EndedBecause::DidNotAttach,
                tail: String::new(),
                abandoned: abandoned(),
            }),
            true,
            Cause::Device,
        ),
        (
            "record_or_abandon (ledger not written)",
            E::Start(StartError::Unwritable {
                error: Unwritable::Ledger(smix_lease::store::LeaseError::Io {
                    path: "l".into(),
                    source: io(),
                }),
                abandoned: abandoned(),
            }),
            true,
            Cause::Host,
        ),
        (
            "record_or_abandon (no place for ledgers)",
            E::Start(StartError::Unwritable {
                error: Unwritable::NoPlace("no HOME".into()),
                abandoned: abandoned(),
            }),
            true,
            Cause::Host,
        ),
        (
            "record_or_abandon (process table unread)",
            E::Start(StartError::Unreadable {
                error: smix_lease::procinfo::ProcUnreadable("ps: EIO".into()),
                abandoned: abandoned(),
            }),
            true,
            Cause::Host,
        ),
        (
            "system UI down",
            screen(aw, Some(false), Some(false), None, None),
            true,
            Cause::Device,
        ),
        (
            "not responding",
            screen(aw, Some(false), Some(true), Some("x"), None),
            true,
            Cause::Device,
        ),
        (
            "display off",
            screen(Some(Asleep), None, Some(true), None, None),
            true,
            Cause::Device,
        ),
        (
            "locked",
            screen(aw, Some(true), Some(true), None, None),
            true,
            Cause::Device,
        ),
        (
            "covered by a window",
            screen(
                aw,
                Some(false),
                Some(true),
                None,
                Some("com.example.dialog"),
            ),
            true,
            Cause::Device,
        ),
        (
            "awake and unlocked",
            screen(aw, Some(false), Some(true), None, None),
            true,
            Cause::Smix,
        ),
        (
            "screen not read",
            screen(None, None, None, None, None),
            true,
            Cause::Unknown,
        ),
        (
            "awake, lock screen not read",
            screen(aw, None, Some(true), None, None),
            true,
            Cause::Unknown,
        ),
        (
            "lock screen read, display not",
            screen(None, Some(false), Some(true), None, None),
            true,
            Cause::Unknown,
        ),
        (
            "taken back",
            E::TakenBack {
                error: Box::new(E::Start(StartError::Spawn(io()))),
                back: TakenBack {
                    serial: serial(),
                    verdict: Ok("nothing of it is running".into()),
                    rows: Err("not written".into()),
                },
            },
            true,
            Cause::Host,
        ),
        (
            "taken back, unjudged inside",
            E::TakenBack {
                error: Box::new(E::Ended {
                    port: 28080,
                    status: std::process::ExitStatus::from_raw(1 << 8),
                    because: EndedBecause::Unrecognised,
                    tail: String::new(),
                }),
                back: TakenBack {
                    serial: serial(),
                    verdict: Err(DownError::Failed("left".into())),
                    rows: Ok(()),
                },
            },
            true,
            Cause::Unknown,
        ),
        (
            "not listed, unregistered",
            E::NotListed { serial: serial() },
            false,
            Cause::Flow,
        ),
        (
            "not listed, registered",
            E::NotListed { serial: serial() },
            true,
            Cause::Device,
        ),
    ]
}

/// A runner that was running when it was stopped.
pub(super) fn abandoned() -> Abandoned {
    Abandoned {
        pid: 4242,
        host: Ok(std::process::ExitStatus::from_raw(9)),
        device: Ok(()),
    }
}

fn screen(
    wakefulness: Option<smix_adb::Wakefulness>,
    keyguard: Option<bool>,
    system_ui: Option<bool>,
    not_responding: Option<&str>,
    in_front: Option<&str>,
) -> AndroidUpError {
    AndroidUpError::NoApp {
        port: 28080,
        serial: serial(),
        why: "no readable application window is attached".into(),
        screen: ScreenState {
            wakefulness,
            keyguard_showing: keyguard,
            system_ui_running: system_ui,
            not_responding: not_responding.map(str::to_string),
            focus: None,
            in_front: in_front.map(str::to_string),
        },
    }
}

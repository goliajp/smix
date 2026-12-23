//! Android display, focus and system UI state reported by adb.

use crate::{Wakefulness, parse_wakefulness};

/// The package the status bar, the shade and the lock screen belong to.
const SYSTEM_UI: &str = "com.android.systemui";

/// What the device said about its screen when no app could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenState {
    /// `mWakefulness=` from `dumpsys power`; `None` when it could not be read.
    pub wakefulness: Option<Wakefulness>,
    /// `isKeyguardShowing=` from `dumpsys window`; `None` when it could not be read.
    pub keyguard_showing: Option<bool>,
    /// Whether `com.android.systemui` has a process; `None` when it could not be read.
    pub system_ui_running: Option<bool>,
    /// The package a system "isn't responding" dialog names, when one is on screen.
    pub not_responding: Option<String>,
    /// The title of the window holding the input focus (`mCurrentFocus=`
    /// in `dumpsys window`); `None` when no window holds it or it could
    /// not be read.
    pub focus: Option<String>,
    /// The package of the window the runner reports holding the focus,
    /// when that is neither system UI nor unreadable — set by the caller,
    /// which has the runner's window list.
    pub in_front: Option<String>,
}

impl ScreenState {
    /// The package of whatever is in front of the app: the runner's
    /// focused window, or else the platform's focused activity. A focused
    /// window title that is not `package/activity` names no package
    /// (`NotificationShade` is system UI's), so it is not guessed at.
    pub fn covering(&self) -> Option<&str> {
        if let Some(p) = &self.in_front {
            return Some(p);
        }
        let (owner, _) = self.focus.as_deref()?.split_once('/')?;
        // An overlay's title carries its window type first:
        // `Sys2038:dev.smix.fixture/…` (measured, API 36).
        let package = owner.rsplit_once(':').map_or(owner, |(_, p)| p);
        (package != SYSTEM_UI).then_some(package)
    }
}

/// The focused window's title out of `dumpsys window`: what follows the
/// user id in `mCurrentFocus=Window{<hash> u<user> <title>}`.
pub fn parse_current_focus(dump: &str) -> Option<String> {
    let rest = dump
        .lines()
        .find_map(|line| line.trim().strip_prefix("mCurrentFocus="))?
        .trim()
        .strip_prefix("Window{")?
        .strip_suffix('}')?;
    let mut words = rest.splitn(3, ' ');
    let (_hash, user, title) = (words.next()?, words.next()?, words.next()?);
    (user.starts_with('u') && !title.is_empty()).then(|| title.to_string())
}

/// `isKeyguardShowing=` out of `dumpsys window`.
pub fn parse_keyguard_showing(dump: &str) -> Option<bool> {
    let value = dump
        .lines()
        .find_map(|line| line.trim().strip_prefix("isKeyguardShowing="))?
        .trim();
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// The package named by an "Application Not Responding" window in `dumpsys window windows`.
pub fn parse_not_responding(dump: &str) -> Option<String> {
    let rest = dump.split("Application Not Responding: ").nth(1)?;
    let name: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '}')
        .collect();
    (!name.is_empty()).then_some(name)
}

impl crate::AdbClient {
    /// Read the posted notification list, including its title and body extras.
    pub async fn notification_dump(&self, serial: &str) -> Result<String, crate::AdbError> {
        self.shell(serial, &["dumpsys", "notification", "--noredact"])
            .await
    }

    /// Open the notification shade. The caller can observe focus to verify it opened.
    pub async fn expand_notifications(&self, serial: &str) -> Result<(), crate::AdbError> {
        self.shell(serial, &["cmd", "statusbar", "expand-notifications"])
            .await?;
        Ok(())
    }

    /// Whether a focused window is the System UI notification shade.
    pub async fn notification_shade_focused(&self, serial: &str) -> Result<bool, crate::AdbError> {
        use std::time::Duration;

        let deadline = crate::wait::Deadline::after(Duration::from_secs(3));
        loop {
            let look = deadline.look();
            let dump = self.shell(serial, &["dumpsys", "window"]).await?;
            let mut focused = dump.lines().filter_map(parse_current_focus).peekable();
            if focused.peek().is_some() {
                return Ok(focused.any(|title| title == "NotificationShade"));
            }
            if deadline.passed_by(look) {
                return Err(crate::AdbError::Malformed {
                    subcommand: "shell dumpsys window".into(),
                    detail: format!("{serial}: could not read a focused window within 3 s"),
                });
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

/// Ask System UI to collapse the notification shade. The caller observes the
/// foreground windows to establish whether the shade actually disappeared.
pub fn collapse_shade(serial: &str) -> Result<(), crate::AdbError> {
    crate::binary::shell_output(serial, &["cmd", "statusbar", "collapse"])?;
    Ok(())
}

/// Read the screen state of `serial` through adb.
pub fn read(serial: &str) -> ScreenState {
    use crate::bounded::{READ_BOUND, read_within};
    let dump = |args: &[&str]| {
        read_within(crate::device_command(serial).args(args), READ_BOUND)
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let window = dump(&["shell", "dumpsys", "window"]);
    ScreenState {
        wakefulness: dump(&["shell", "dumpsys", "power"]).and_then(|d| parse_wakefulness(&d)),
        keyguard_showing: window.as_deref().and_then(parse_keyguard_showing),
        focus: window.as_deref().and_then(parse_current_focus),
        in_front: None,
        system_ui_running: read_within(
            crate::device_command(serial).args(["shell", "pidof", SYSTEM_UI]),
            READ_BOUND,
        )
        .and_then(|out| pidof_result(&out).map(|pids| !pids.is_empty())),
        not_responding: dump(&["shell", "dumpsys", "window", "windows"])
            .and_then(|d| parse_not_responding(&d)),
    }
}

// pidof exits 1 silently when the process is absent. adb can also exit 1
// when the device is offline, in which case it has observed no process state.
pub(crate) fn pidof_result(out: &std::process::Output) -> Option<Vec<u32>> {
    match out.status.code() {
        Some(0) => {
            let text = std::str::from_utf8(&out.stdout).ok()?;
            let pids: Vec<u32> = text
                .split_whitespace()
                .map(|pid| match pid.parse() {
                    Ok(n) if n > 0 => Some(n),
                    Ok(_) | Err(_) => None,
                })
                .collect::<Option<_>>()?;
            (!pids.is_empty()).then_some(pids)
        }
        Some(1) if out.stderr.trim_ascii().is_empty() && out.stdout.trim_ascii().is_empty() => {
            Some(Vec::new())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::pidof_result;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    #[test]
    fn an_offline_device_does_not_report_a_missing_system_ui_process() {
        for (code, stdout, stderr, expected) in [
            (0, "412 413\n", "", Some(vec![412, 413])),
            (0, "", "", None),
            (0, "unknown", "", None),
            (1, "412", "", None),
            (1, "", "", Some(vec![])),
            (1, "", "adb: device offline", None),
            (127, "", "pidof: not found", None),
        ] {
            assert_eq!(
                pidof_result(&Output {
                    status: ExitStatus::from_raw(code << 8),
                    stdout: stdout.as_bytes().to_vec(),
                    stderr: stderr.as_bytes().to_vec(),
                }),
                expected
            );
        }
    }
}

//! Synchronous inventory queries for a host listing Android devices.

use std::time::Duration;

use crate::bounded::Unfinished;

/// Serial, connection state and model reported by the adb server.
/// Returns an empty inventory when adb cannot be queried.
pub fn devices() -> Vec<(String, String, String)> {
    // An adb that cannot start has said why, once, on stderr.
    let Ok(mut adb) = crate::std_command() else {
        return Vec::new();
    };
    let Ok(out) = adb.args(["devices", "-l"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_adb_devices(&String::from_utf8_lossy(&out.stdout))
}

/// Parse `adb devices -l` output.
///
/// Split out from the call so the parsing is testable without a device:
/// the shape of that output is the only thing worth asserting, and it
/// is not worth an emulator to assert it.
fn parse_adb_devices(list: &str) -> Vec<(String, String, String)> {
    list.lines()
        .skip_while(|l| l.starts_with("List of devices"))
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?.to_string();
            let state = fields.next()?.to_string();
            let model = fields
                .find_map(|f| f.strip_prefix("model:"))
                .unwrap_or("")
                .to_string();
            Some((serial, state, model))
        })
        .collect()
}

/// The resumed package and activity when dumpsys can identify them.
pub fn resumed_activity(serial: &str) -> Option<(String, String)> {
    let out = crate::device_command(serial)
        .args(["shell", "dumpsys", "activity", "activities"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    crate::parse_resumed_activity(&String::from_utf8_lossy(&out.stdout))
}

/// How long a device's shell is given to answer one of a listing's
/// questions. A device that answers does so in well under a second; one
/// whose adbd has stopped answering kept the listing waiting with it.
pub const SHELL_READ_BOUND: Duration = Duration::from_secs(5);

/// A device that did not answer a listing's question within
/// [`SHELL_READ_BOUND`]; the adb call was ended.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{serial} did not answer `{question}` within {}s", after.as_secs())]
pub struct ShellUnanswered {
    /// The device's serial.
    pub serial: String,
    /// The shell command it was asked.
    pub question: String,
    /// How long it was given.
    pub after: Duration,
}

/// The stdout of `adb -s <serial> shell <question>` when it succeeded;
/// `None` when adb could not run or the shell failed.
fn shell_read(serial: &str, question: &str) -> Result<Option<String>, ShellUnanswered> {
    let mut cmd = std::process::Command::new(&crate::adb_path().0);
    cmd.args(["-s", serial, "shell", question]);
    match crate::bounded::output_within(cmd, SHELL_READ_BOUND) {
        Ok(out) => Ok(out
            .status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())),
        Err(Unfinished::NotRun(_)) => Ok(None),
        Err(Unfinished::TimedOut) => Err(ShellUnanswered {
            serial: serial.to_string(),
            question: question.to_string(),
            after: SHELL_READ_BOUND,
        }),
    }
}

/// OS release reported by a device the caller is allowed to query.
///
/// # Errors
///
/// The device did not answer within [`SHELL_READ_BOUND`].
pub fn os_release(serial: &str) -> Result<Option<String>, ShellUnanswered> {
    let said = shell_read(serial, "getprop ro.build.version.release")?;
    Ok(said.map(|out| out.trim().to_owned()))
}

/// A running Android device's form factor, read in one shell.
///
/// # Errors
///
/// The device did not answer within [`SHELL_READ_BOUND`].
pub fn form_factor(serial: &str) -> Result<Option<&'static str>, ShellUnanswered> {
    let _span = smix_timing::span_with(|| format!("spawn adb -s {serial} shell getprop/wm"));
    let said = shell_read(
        serial,
        "getprop ro.build.characteristics; echo @; wm size; echo @; wm density",
    )?;
    Ok(said.and_then(|out| of_android_answer(&out)))
}

/// The build's own word first (`tablet`, `tv`, `watch` in
/// `ro.build.characteristics`); a build that names none of them is a tablet
/// when its smallest width is 600 dp or more, which is the line Android's
/// own `sw600dp` resources draw.
fn of_android_answer(out: &str) -> Option<&'static str> {
    let mut parts = out.split('@');
    let characteristics = parts.next()?;
    let named = characteristics
        .trim()
        .split(',')
        .find_map(|c| match c.trim() {
            "tablet" => Some("tablet"),
            "tv" => Some("tv"),
            "watch" => Some("watch"),
            _ => None,
        });
    if named.is_some() {
        return named;
    }
    let (w, h) = last_value(parts.next()?, "size:")?
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))?;
    let density: u32 = last_value(parts.next()?, "density:")?.parse().ok()?;
    if density == 0 {
        return None;
    }
    let smallest_dp = u64::from(w.min(h)) * 160 / u64::from(density);
    Some(if smallest_dp >= 600 {
        "tablet"
    } else {
        "phone"
    })
}

/// The value of the last line ending a `… size:` / `… density:` label: an
/// `Override` line follows the `Physical` one and is what apps are given.
fn last_value<'a>(block: &'a str, label: &str) -> Option<&'a str> {
    block
        .lines()
        .filter_map(|l| l.split_once(label).map(|(_, v)| v.trim()))
        .next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_naming_tablet_is_a_tablet_whatever_its_width() {
        let out = "tablet\n@\nPhysical size: 1080x2340\n@\nPhysical density: 440\n";
        assert_eq!(of_android_answer(out), Some("tablet"));
        assert_eq!(
            of_android_answer(
                "nosdcard,tv\n@\nPhysical size: 1920x1080\n@\nPhysical density: 320\n"
            ),
            Some("tv")
        );
    }

    #[test]
    fn a_build_that_does_not_say_is_judged_by_its_smallest_width() {
        // 1080 px at 440 dpi is 392 dp
        let phone = "emulator\n@\nPhysical size: 1080x2340\n@\nPhysical density: 440\n";
        assert_eq!(of_android_answer(phone), Some("phone"));
        // 1600 px at 320 dpi is 800 dp, whichever way it is turned
        let tablet = "default\n@\nPhysical size: 2560x1600\n@\nPhysical density: 320\n";
        assert_eq!(of_android_answer(tablet), Some("tablet"));
    }

    #[test]
    fn an_override_is_what_apps_are_given() {
        let out = "phone\n@\nPhysical size: 1080x2340\nOverride size: 2000x2400\n@\nPhysical density: 440\nOverride density: 320\n";
        assert_eq!(of_android_answer(out), Some("tablet"));
    }

    #[test]
    fn an_answer_without_a_size_says_nothing() {
        assert_eq!(of_android_answer("phone\n@\n@\n"), None);
        assert_eq!(of_android_answer(""), None);
        assert_eq!(
            of_android_answer("default@Physical size: 4294967295x4294967295@Physical density: 320"),
            Some("tablet")
        );
        assert_eq!(
            of_android_answer("phone\n@\nPhysical size: 1080x2340\n@\nPhysical density: 0\n"),
            None
        );
    }

    #[test]
    fn adb_devices_output_parses_to_serial_state_and_model() {
        let out = "List of devices attached\n\
                   emulator-6554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:1\n\
                   R5CT10ABCDE            unauthorized usb:337641472X transport_id:2\n\
                   \n";
        let got = parse_adb_devices(out);
        assert_eq!(
            got,
            vec![
                (
                    "emulator-6554".to_string(),
                    "device".to_string(),
                    "sdk_gphone64_arm64".to_string()
                ),
                (
                    "R5CT10ABCDE".to_string(),
                    "unauthorized".to_string(),
                    String::new()
                ),
            ]
        );
    }
}

//! A device command that failed for want of a system service.
//!
//! `cmd` and the shell commands built on it (`input`, `pm`, `settings`)
//! look their service up before they do anything. On a system that has
//! booted each service named here is registered, so one that is missing is
//! a system still starting, and the command did nothing.

use crate::AdbError;

const MISSING: &str = "Can't find service: ";

/// Services every Android system the runner installs on (API 33 and newer)
/// registers before it says it has booted. A service outside this list may
/// be one the device does not have.
const CORE: [&str; 15] = [
    "activity",
    "activity_task",
    "alarm",
    "connectivity",
    "display",
    "input",
    "locale",
    "lock_settings",
    "package",
    "power",
    "settings",
    "statusbar",
    "uimode",
    "user",
    "window",
];

/// The core service `stderr` says was not found, if it says so.
fn missing(stderr: &str) -> Option<&'static str> {
    let named = stderr
        .lines()
        .find_map(|line| line.split_once(MISSING))?
        .1
        .trim();
    CORE.into_iter().find(|service| *service == named)
}

/// What a one-shot command's failure adds where its words are those of a
/// device that has not finished starting; nothing otherwise.
pub(crate) fn said_starting(stderr: &str) -> &'static str {
    match missing(stderr) {
        Some(_) => {
            ". The device has not finished starting: it is still booting, or its system is \
             restarting. Run the command again once it has booted"
        }
        None => "",
    }
}

/// How much of `subcommand` was left undone: commands joined with `&&` stop
/// at the one that failed, and those before it were carried out.
pub(crate) fn undone(subcommand: &str) -> &'static str {
    if subcommand.contains(" && ") {
        "may have been carried out only in part"
    } else {
        "was not carried out"
    }
}

/// `e`, or [`AdbError::Starting`] where it is a shell command that exited
/// for want of a core service.
pub(crate) fn or_starting(e: AdbError) -> AdbError {
    match e {
        AdbError::NonZeroExit {
            subcommand,
            serial: Some(serial),
            code,
            stderr,
        } if subcommand.starts_with("shell ") && missing(&stderr).is_some() => AdbError::Starting {
            subcommand,
            serial,
            code,
            stderr: stderr.trim().to_owned(),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exited(subcommand: &str, serial: Option<&str>, stderr: &str) -> AdbError {
        AdbError::NonZeroExit {
            subcommand: subcommand.into(),
            serial: serial.map(str::to_owned),
            code: 20,
            stderr: stderr.into(),
        }
    }

    #[test]
    fn a_core_service_not_found_is_a_device_still_starting() {
        let key = "shell input keyevent KEYCODE_SLEEP";
        let e = or_starting(exited(
            key,
            Some("emulator-6620"),
            "cmd: Can't find service: input\n",
        ));
        assert!(matches!(e, AdbError::Starting { .. }), "{e:?}");
        assert_eq!(
            e.to_string(),
            "emulator-6620 has not finished starting, so `input keyevent KEYCODE_SLEEP` was not \
             carried out: it exited 20 with \"cmd: Can't find service: input\". This answer comes \
             from a device still booting or from one whose system is restarting; which of the two \
             was not read. Run the command again once it has booted; `smix sim boot --device \
             emulator-6620` waits for an emulator adb lists"
        );
    }

    /// A system can restart between two commands sent as one.
    #[test]
    fn commands_joined_into_one_may_have_been_carried_out_in_part() {
        let e = or_starting(exited(
            "shell settings put global a 1 && settings put global b 1",
            Some("x"),
            "cmd: Can't find service: settings",
        ));
        assert!(matches!(e, AdbError::Starting { .. }), "{e:?}");
        let words = e.to_string();
        assert!(
            words.contains("b 1` may have been carried out only in part"),
            "{words}"
        );
    }

    /// Any other exit keeps its words: a service a booted device may lack,
    /// a refusal that names no service, and a command of adb's own.
    #[test]
    fn any_other_exit_is_left_as_it_was() {
        let rows = [
            exited(
                "shell cmd vibrator_manager list",
                Some("x"),
                "cmd: Can't find service: vibrator_manager",
            ),
            exited("shell input text a", Some("x"), "Error: Invalid arguments"),
            exited(
                "install -r a.apk",
                Some("x"),
                "cmd: Can't find service: package",
            ),
            exited("shell input text a", None, "cmd: Can't find service: input"),
        ];
        let mut read = 0;
        for e in rows {
            let words = e.to_string();
            let after = or_starting(e);
            assert!(matches!(after, AdbError::NonZeroExit { .. }), "{after:?}");
            assert_eq!(after.to_string(), words);
            read += 1;
        }
        assert_eq!(read, 4);
    }
}

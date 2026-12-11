//! Read, change and restore settings on the selected simulator or emulator.

use smix_lease::environment::EnvChange;

pub mod commands;
mod failure;
pub mod tag;
use commands::{Command, Tool};
pub use failure::{NotPutBack, PutFailure, ReadFailure, StepFailure, Unparsed};

/// Makes the `adb` command a step runs, the device not yet named.
pub type Adb<'a> = &'a dyn Fn() -> Result<std::process::Command, String>;

/// Run one command against `device_id`; its standard output.
///
/// # Errors
///
/// It could not start, or it exited unsuccessfully; the words say which.
pub fn run(device_id: &str, c: &Command, adb: Adb<'_>) -> Result<String, String> {
    step(device_id, c, adb).map_err(|e| e.to_string())
}

fn step(device_id: &str, c: &Command, adb: Adb<'_>) -> Result<String, StepFailure> {
    let mut p = match c.tool {
        Tool::Simctl => smix_simctl::blocking::command(),
        Tool::AdbShell => smix_adb::environment::Channel::Shell
            .command(device_id, adb)
            .map_err(StepFailure::NoAdb)?,
        Tool::AdbEmu => smix_adb::environment::Channel::Console
            .command(device_id, adb)
            .map_err(StepFailure::NoAdb)?,
    };
    let out = p
        .args(&c.args)
        .output()
        .map_err(|error| StepFailure::NotStarted {
            args: c.args.clone(),
            error,
        })?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() && !stdout.starts_with("KO:") {
        Ok(stdout)
    } else {
        Err(StepFailure::Answered {
            args: c.args.clone(),
            stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// What `setting` holds on `device_id` now, in the device's spelling.
///
/// # Errors
///
/// It cannot be read there, or its answer was not understood.
pub fn current(
    device_id: &str,
    setting: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<String, String> {
    read_now(device_id, setting, app, adb).map_err(|e| e.to_string())
}

fn read_now(
    device_id: &str,
    setting: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<String, ReadFailure> {
    let answers = commands::read(device_id, setting, app)
        .map_err(ReadFailure::NoCommand)?
        .iter()
        .map(|c| step(device_id, c, adb))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ReadFailure::Step)?;
    commands::parsed(device_id, setting, &answers).map_err(ReadFailure::Unparsed)
}

/// Whether a setting that was set reads back as the value asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBack {
    /// It read back as asked.
    pub verified: bool,
    /// Why not, with the value read when one was; `None` when verified.
    pub why: Option<String>,
}

/// Set `setting` to `value` (the device's spelling), then read it back.
///
/// # Errors
///
/// A command that sets it failed. A read that failed, or one that gave
/// another value, is an answer and not an error.
pub fn set_and_read(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<ReadBack, String> {
    let why = set_then_read(device_id, setting, value, app, adb).map_err(|e| e.to_string())?;
    Ok(ReadBack {
        verified: why.is_none(),
        why: why.map(|e| e.to_string()),
    })
}

/// [`set_and_read`], with why it did not read back as `value` as a type.
fn set_then_read(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<Option<PutFailure>, PutFailure> {
    for c in commands::set(device_id, setting, value, app).map_err(PutFailure::NoCommand)? {
        step(device_id, &c, adb).map_err(PutFailure::Step)?;
    }
    Ok(match read_now(device_id, setting, app, adb) {
        Ok(now) if now == value => None,
        Ok(now) => Some(PutFailure::ReadsBack {
            setting: setting.to_string(),
            value: value.to_string(),
            now,
        }),
        Err(why) => Some(PutFailure::NotReadBack {
            setting: setting.to_string(),
            value: value.to_string(),
            why,
        }),
    })
}

/// Set `setting` to `value` (the device's spelling) and read it back.
///
/// # Errors
///
/// A command failed, or the setting does not read back as `value`.
pub fn put(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<(), String> {
    put_typed(device_id, setting, value, app, adb).map_err(|e| e.to_string())
}

fn put_typed(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<(), PutFailure> {
    set_then_read(device_id, setting, value, app, adb)?.map_or(Ok(()), Err)
}

/// Put back every change, newest first; one for each that failed.
pub fn restore(device_id: &str, changes: &[EnvChange], adb: Adb<'_>) -> Vec<NotPutBack> {
    changes
        .iter()
        .rev()
        .filter_map(|c| {
            put_typed(device_id, &c.setting, &c.before, c.app.as_deref(), adb)
                .err()
                .map(|why| NotPutBack {
                    setting: c.setting.clone(),
                    before: c.before.clone(),
                    why,
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMU: &str = "emulator-6554";

    /// An `adb` that is a shell script: `on_put` runs for the command that
    /// sets the font scale, `on_get` for the one that reads it.
    fn adb(
        dir: &std::path::Path,
        on_put: &str,
        on_get: &str,
    ) -> impl Fn() -> Result<std::process::Command, String> {
        let script = dir.join("adb");
        let body = format!(
            "case \"$*\" in\n  *'settings put system font_scale'*) {on_put} ;;\n  \
             *'settings get system font_scale'*) {on_get} ;;\n  *) exit 64 ;;\nesac\n"
        );
        std::fs::write(&script, body).expect("write the script");
        move || {
            let mut c = std::process::Command::new("sh");
            c.arg(&script);
            Ok(c)
        }
    }

    fn set_text_size(on_put: &str, on_get: &str) -> Result<ReadBack, String> {
        let dir = tempfile::tempdir().expect("tempdir");
        set_and_read(
            EMU,
            "textSize",
            "1.15",
            None,
            &adb(dir.path(), on_put, on_get),
        )
    }

    /// The answer of a set that worked; a call that failed instead is the
    /// judgement these tests exist for.
    fn answered(on_get: &str) -> ReadBack {
        match set_text_size("true", on_get) {
            Ok(read) => read,
            Err(e) => panic!(
                "the set worked and the call failed instead of answering verified: false: {e}"
            ),
        }
    }

    #[test]
    fn a_setting_that_reads_back_as_asked_is_verified() {
        let read = answered("echo 1.15");
        assert!(read.verified, "{read:?}");
        assert_eq!(read.why, None);
    }

    #[test]
    fn a_setting_that_reads_back_as_something_else_says_what_was_read() {
        let read = answered("echo 1.0");
        assert!(!read.verified, "{read:?}");
        let why = read.why.expect("an unverified setting says why");
        assert!(why.contains("\"1.15\""), "what was asked for: {why}");
        assert!(why.contains("\"1.0\""), "what was read: {why}");
    }

    #[test]
    fn a_read_that_fails_is_not_taken_as_verified() {
        let read = answered("exit 1");
        assert!(!read.verified, "{read:?}");
        let why = read.why.expect("an unverified setting says why");
        assert!(why.contains("could not be read back"), "{why}");
    }

    #[test]
    fn a_set_that_fails_is_an_error() {
        let said = set_text_size("exit 1", "echo 1.15").expect_err("the set failed");
        assert!(said.contains("settings put system font_scale"), "{said}");
    }

    #[test]
    fn putting_a_value_back_still_fails_when_it_reads_back_as_something_else() {
        let dir = tempfile::tempdir().expect("tempdir");
        let adb = adb(dir.path(), "true", "echo 1.0");
        let said = put(EMU, "textSize", "1.15", None, &adb)
            .expect_err("a value not put back is a failure");
        assert!(said.contains("reads back \"1.0\""), "{said}");
    }

    /// Each way a restore gives up is its own variant, with the sentence
    /// the `String` it replaced held.
    #[test]
    fn a_setting_not_put_back_says_which_step_gave_up() {
        let dir = tempfile::tempdir().expect("tempdir");
        let change = |setting: &str| EnvChange {
            setting: setting.into(),
            before: "1.15".into(),
            app: None,
        };
        let missing = || -> Result<std::process::Command, String> {
            Ok(std::process::Command::new(dir.path().join("no-adb-here")))
        };
        let unusable = || -> Result<std::process::Command, String> { Err("adb is off".into()) };
        // each adb is a script of its own directory's
        let (one, two) = (
            tempfile::tempdir().expect("tempdir"),
            tempfile::tempdir().expect("tempdir"),
        );
        let other = adb(one.path(), "true", "echo 1.0");
        let refused = adb(two.path(), "echo no >&2; exit 1", "echo 1.15");
        let mut seen = 0;
        for (adb, setting, shape) in [
            (&missing as Adb<'_>, "textSize", "not started"),
            (&unusable, "textSize", "no adb"),
            (&other, "textSize", "reads back"),
            (&refused, "textSize", "answered"),
            (&other, "made-up", "no command"),
        ] {
            let failed = restore(EMU, &[change(setting)], adb);
            let [one] = failed.as_slice() else {
                panic!("{shape}: one change, one failure: {failed:?}");
            };
            let matched = match &one.why {
                PutFailure::Step(StepFailure::NotStarted { .. }) => "not started",
                PutFailure::Step(StepFailure::NoAdb(_)) => "no adb",
                PutFailure::ReadsBack { .. } => "reads back",
                PutFailure::Step(StepFailure::Answered { .. }) => "answered",
                PutFailure::NoCommand(_) => "no command",
                PutFailure::NotReadBack { .. } => "not read back",
            };
            assert_eq!(matched, shape, "{one}");
            assert!(
                one.to_string()
                    .starts_with(&format!("{setting} not put back to \"1.15\": ")),
                "{one}"
            );
            seen += 1;
        }
        assert_eq!(seen, 5);
    }
}

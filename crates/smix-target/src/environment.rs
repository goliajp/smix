//! Read, change and restore settings on the selected simulator or emulator.

use smix_lease::environment::EnvChange;

pub mod commands;
use commands::{Command, Tool};

/// Makes the `adb` command a step runs, the device not yet named.
pub type Adb<'a> = &'a dyn Fn() -> Result<std::process::Command, String>;

/// Run one command against `device_id`; its standard output.
///
/// # Errors
///
/// It could not start, or it exited unsuccessfully; the words say which.
pub fn run(device_id: &str, c: &Command, adb: Adb<'_>) -> Result<String, String> {
    let mut p = match c.tool {
        Tool::Simctl => smix_simctl::blocking::command(),
        Tool::AdbShell => {
            let mut p = adb()?;
            p.args(["-s", device_id, "shell"]);
            p
        }
        Tool::AdbEmu => {
            let mut p = adb()?;
            p.args(["-s", device_id, "emu"]);
            p
        }
    };
    let out = p
        .args(&c.args)
        .output()
        .map_err(|e| format!("{}: {e}", c.args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() && !stdout.starts_with("KO:") {
        Ok(stdout)
    } else {
        Err(format!(
            "`{}` answered {}{}",
            c.args.join(" "),
            stdout.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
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
    let answers = commands::read(device_id, setting, app)?
        .iter()
        .map(|c| run(device_id, c, adb))
        .collect::<Result<Vec<_>, _>>()?;
    commands::parse(device_id, setting, &answers)
}

/// Set `setting` to `value` (the device's spelling) and read it back.
///
/// # Errors
///
/// A command failed, or the setting reads back as something else.
pub fn put(
    device_id: &str,
    setting: &str,
    value: &str,
    app: Option<&str>,
    adb: Adb<'_>,
) -> Result<(), String> {
    for c in commands::set(device_id, setting, value, app)? {
        run(device_id, &c, adb)?;
    }
    let now = current(device_id, setting, app, adb)?;
    if now == value {
        Ok(())
    } else {
        Err(format!(
            "{setting} was set to {value:?} and reads back {now:?}"
        ))
    }
}

/// Put back every change, newest first; one line for each that failed.
pub fn restore(device_id: &str, changes: &[EnvChange], adb: Adb<'_>) -> Vec<String> {
    changes
        .iter()
        .rev()
        .filter_map(|c| {
            put(device_id, &c.setting, &c.before, c.app.as_deref(), adb)
                .err()
                .map(|e| format!("{} not put back to {:?}: {e}", c.setting, c.before))
        })
        .collect()
}

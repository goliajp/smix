//! A boot under the machine's own lock, when the machine says how to take
//! one.
//!
//! Some machines share their cores with benchmarks and keep a lock that a
//! benchmark waits on and every heavy job waits for. smix knows nothing of
//! any particular lock: a machine that has one names it in two settings,
//! each a command prefix smix adds a note and then a command to:
//!
//! - `SMIX_BOOT_LOCK`: what the boot itself runs under, once there is room
//!   (the wait for room takes no lock: a waiting holder keeps others
//!   waiting with it). The note says `smix boots <device> for <who>`.
//! - `SMIX_DEVICE_HOLD`: what keeps the device declared while it stays up,
//!   a watch that ends when the device is no longer running. The note says
//!   `smix keeps <device> up (<udid>)`.
//!
//! With neither set, a boot is what it always was.

use crate::CliError;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};

/// Set in the boot that runs under the lock, so it does not take it again;
/// also set by `--host`, which takes the lock on the other machine itself.
pub(crate) const LOCKED: &str = "SMIX_BOOT_LOCKED";

fn prefix(var: &str) -> Option<Vec<String>> {
    std::env::var(var)
        .ok()
        .map(|v| v.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .filter(|w| !w.is_empty())
}

fn who() -> String {
    ["SMIX_LEASE_HOLDER", "SMIX_OWNER"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "someone".into())
}

/// Run this boot again under `SMIX_BOOT_LOCK` and keep the device declared
/// under `SMIX_DEVICE_HOLD`; `None` when the machine names no lock or this
/// already is the boot under it. The room has been waited for already.
pub(crate) fn boot_under_lock(
    device: &str,
    unlock_pin: Option<&str>,
) -> Result<Option<ExitCode>, CliError> {
    if std::env::var_os(LOCKED).is_some() {
        return Ok(None);
    }
    let Some(lock) = prefix("SMIX_BOOT_LOCK") else {
        return Ok(None);
    };
    let me =
        std::env::current_exe().map_err(|e| CliError::host(format!("which smix is this: {e}")))?;
    let args: Vec<String> = without(without_wait(std::env::args().skip(1)), "--unlock-pin");
    let mut under_lock = Command::new(&lock[0]);
    under_lock
        .args(&lock[1..])
        .arg(format!("smix boots {device} for {}", who()))
        .arg(&me)
        .args(&args)
        .env(LOCKED, "1");
    // by name, so that the lock's argument list does not hold it
    if let Some(pin) = unlock_pin {
        under_lock.env(crate::boot_unlock::ENV, pin);
    }
    // the command this machine names as its lock was not started
    let failed = |e| CliError::host(format!("SMIX_BOOT_LOCK ({}): {e}", lock[0]));
    let status = if crate::outcome::json() {
        // the boot under the lock prints the object; this process hands it
        // on and prints one of its own only when that boot printed nothing
        let ran = under_lock
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
            .map_err(failed)?;
        if !ran.stdout.is_empty() {
            crate::put_stdout(format_args!("{}", String::from_utf8_lossy(&ran.stdout)));
            crate::outcome::answered();
        }
        ran.status
    } else {
        under_lock.status().map_err(failed)?
    };
    if status.success() {
        // this process read the machine's devices before the boot, which
        // another process made: what it read has the device not running
        crate::host::forget();
        keep_while_up(&me, device)?;
    }
    Ok(Some(ExitCode::from(
        status
            .code()
            .and_then(|c| u8::try_from(c).ok())
            .unwrap_or(1),
    )))
}

/// Start the watch that keeps `device` declared under `SMIX_DEVICE_HOLD`
/// until it is no longer running; nothing when the machine names no hold
/// or a watch for this device is already running.
pub(crate) fn keep_while_up(me: &std::path::Path, device: &str) -> Result<(), CliError> {
    let Some(hold) = prefix("SMIX_DEVICE_HOLD") else {
        return Ok(());
    };
    let mark = format!("smix keeps {device} up");
    if smix_lease::procinfo::list()
        .iter()
        .any(|p| p.cmd.contains(&mark))
    {
        return Ok(());
    }
    let id = crate::resolve_device(device)?;
    let smix = me.display().to_string();
    // `$1` is this smix, `$2` the device's UDID or serial
    let watch = "while \"$1\" sim list 2>/dev/null | awk -v id=\"$2\" '$1 == id && / (Booted|device) / {f=1} END {exit !f}'; do sleep 30; done";
    // a group of its own: the hold command may not pass a TERM on to the
    // loop, so the shutdown ends the group
    let child = Command::new(&hold[0])
        .args(&hold[1..])
        .arg(format!("{mark} ({id})"))
        .args(["sh", "-c", watch, "keeper", &smix, &id])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| CliError::host(format!("SMIX_DEVICE_HOLD ({}): {e}", hold[0])))?;
    if let Some(machine) = smix_lease::store::machine_root()
        && let Err(e) = smix_lease::holder::keeper::record_keeper(&machine, &id, child.id())
    {
        eprintln!(
            "warning: the watch keeping {device} declared runs as process group {} and \
             was not recorded ({e}); shutting the device down will not end it",
            child.id()
        );
    }
    Ok(())
}

/// The command line without `--wait-ms`: the boot under the lock finds the
/// room there or says it is gone, rather than waiting with the lock held.
pub(crate) fn without_wait(args: impl IntoIterator<Item = String>) -> Vec<String> {
    without(args, "--wait-ms")
}

/// The command line without `flag` and its value, in both spellings.
fn without(args: impl IntoIterator<Item = String>, flag: &str) -> Vec<String> {
    let mut args = args.into_iter();
    let mut out = Vec::new();
    while let Some(a) = args.next() {
        if a == flag {
            args.next();
        } else if a.split_once('=').is_none_or(|(name, _)| name != flag) {
            out.push(a);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_is_left_out_in_both_spellings() {
        let args = [
            "sim",
            "boot",
            "--device",
            "x",
            "--wait-ms",
            "600000",
            "--cold",
            "--wait-ms=5",
        ]
        .map(String::from);
        assert_eq!(
            without_wait(args),
            ["sim", "boot", "--device", "x", "--cold"]
        );
    }
}

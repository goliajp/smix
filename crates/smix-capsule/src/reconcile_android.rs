//! The closes reconcile owes an Android device: a reverse route in the
//! adb server, the instrumentation runner, and an emulator smix booted.

use crate::holder_gate::DownError;
use crate::reconcile::Outcome;
use smix_lease::ProcIdentity;

/// `adb reverse --remove` the route the device was dialling.
///
/// There is no process here to signal: the route is a row in the adb
/// server, which is why this is the one close in the plan that names
/// only a device and a port.
///
/// A device that has gone — unplugged, or an emulator switched off —
/// took its routes with it, so adb's "device not found" is the state
/// this close wanted. Nothing else is read that way: an adb that is
/// missing, or a route that refuses to go, is reported.
pub(crate) fn remove_reverse_port(serial: &str, device_port: u16) -> Outcome {
    let mut adb = match smix_adb::std_command() {
        Ok(c) => c,
        Err(why) => return Outcome::Failed(why),
    };
    let out = adb
        .args([
            "-s",
            serial,
            "reverse",
            "--remove",
            &format!("tcp:{device_port}"),
        ])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            Outcome::Closed(format!("route {serial} tcp:{device_port} removed"))
        }
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            if device_is_gone(&stderr) {
                Outcome::AlreadyGone(format!(
                    "route {serial} tcp:{device_port} went with the device"
                ))
            } else {
                Outcome::Failed(format!(
                    "adb -s {serial} reverse --remove tcp:{device_port} failed: {}",
                    stderr.trim()
                ))
            }
        }
        Err(e) => Outcome::Failed(format!(
            "could not run adb -s {serial} reverse --remove tcp:{device_port}: {e}"
        )),
    }
}

/// Does adb's complaint mean the device itself is no longer there?
///
/// Read from stderr because adb exits 1 for both "no such device" and
/// "that route is not open", and only the first is a close that already
/// happened.
fn device_is_gone(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    // Measured 2026-09-23: `adb -s emulator-9999 reverse --remove
    // tcp:8080` answers `adb: error: device 'emulator-9999' not found`.
    // The serial sits between the two words, so a match on "device not
    // found" never fires — the first draft here had exactly that, and
    // the test caught it.
    (s.contains("device ") && s.contains(" not found"))
        || s.contains("device offline")
        || s.contains("no devices")
}

/// An emulator is stopped the one way that lets it quit cleanly, `emu
/// kill`, and is done when adb no longer lists it. `simctl` has never heard
/// of one: a lease reconcile, and `cleanup`, failed on every emulator smix
/// had booted with "Invalid device".
pub(crate) fn shutdown_emulator(serial: &str) -> Outcome {
    let adb = || smix_adb::std_command();
    let listed = || {
        let out = adb()
            .map_err(std::io::Error::other)
            .and_then(|mut c| c.arg("devices").output());
        emulator_listed(serial, out)
    };
    match listed() {
        Ok(true) => {}
        Ok(false) => {
            return Outcome::AlreadyGone(format!("emulator {serial} was already stopped"));
        }
        Err(why) => {
            return Outcome::Failed(format!("whether {serial} is running is unknown: {why}"));
        }
    }
    match adb().map(|mut c| c.args(["-s", serial, "emu", "kill"]).output()) {
        Ok(Ok(o)) if o.status.success() => {}
        Ok(Ok(o)) => {
            let said = String::from_utf8_lossy(&o.stderr);
            return Outcome::Failed(format!("adb -s {serial} emu kill failed: {}", said.trim()));
        }
        Ok(Err(e)) => return Outcome::Failed(format!("could not run adb emu kill: {e}")),
        Err(e) => return Outcome::Failed(e),
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let look = std::time::Instant::now();
        match listed() {
            Ok(true) => {}
            Ok(false) => return Outcome::Closed(format!("emulator {serial} stopped")),
            Err(why) => {
                return Outcome::Failed(format!(
                    "`emu kill` was sent to {serial}, and whether it stopped is unknown: {why}"
                ));
            }
        }
        if look >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Outcome::Failed(format!(
        "{serial} was still listed by adb 60 s after `emu kill`"
    ))
}

/// Is `serial` in this answer to `adb devices`? `Err` when the answer
/// says nothing: adb did not start, or exited non-zero without a list.
pub(crate) fn emulator_listed(
    serial: &str,
    out: std::io::Result<std::process::Output>,
) -> Result<bool, String> {
    let o = out.map_err(|e| format!("could not run `adb devices`: {e}"))?;
    if !o.status.success() && o.stdout.is_empty() {
        return Err(format!(
            "`adb devices` exited {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout)
        .lines()
        .any(|l| l.split_whitespace().next() == Some(serial)))
}

/// Stop an Android instrumentation runner.
///
/// Hands off to the same teardown `smix runner down --platform android`
/// performs, which ends the on-device server rather than the host-side
/// client — killing the client would leave the server running and the
/// port still answering. Every call it makes names the serial, which is
/// why the ledger row carries one.
pub(crate) fn stop_android_runner(port: u16, serial: &str, proc: &ProcIdentity) -> Outcome {
    stop_android_runner_with(port, serial, proc, crate::runner_android::down)
}

/// [`stop_android_runner`], with the teardown handed in.
fn stop_android_runner_with(
    port: u16,
    serial: &str,
    proc: &ProcIdentity,
    down: impl FnOnce(&str) -> Result<(), DownError>,
) -> Outcome {
    let probe = match smix_lease::holder::probe_checked(proc) {
        Ok(p) => p,
        Err(e) => {
            return Outcome::Failed(format!(
                "android runner on {serial}:{port}: host-side process unreadable: {e}"
            ));
        }
    };
    let how = if !probe.pid_exists {
        "host-side process already exited; ended the on-device server and freed the port"
    } else if !probe.identity_matches {
        "host-side pid was reused — not signalled; ended the on-device server instead"
    } else {
        "stopped"
    };
    match down(serial) {
        Ok(()) => Outcome::Closed(format!("android runner on {serial}:{port}: {how}")),
        Err(DownError::Refused(e)) => {
            Outcome::Refused(format!("android runner on {serial}:{port}: {e}"))
        }
        Err(DownError::Failed(e)) => Outcome::Failed(format!(
            "android runner on {serial}:{port} did not stop: {e}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_android_down_that_failed_is_not_closed() {
        let me = smix_lease::store::identify_self();
        let failed = stop_android_runner_with(22093, "emulator-5554", &me, |_| {
            Err(DownError::Failed("host port 22094 still forwarded".into()))
        });
        assert!(
            matches!(&failed, Outcome::Failed(t) if t.contains("22094")),
            "expected Failed, got {failed:?}"
        );
        assert!(!failed.is_clean());
        let closed = stop_android_runner_with(22093, "emulator-5554", &me, |_| Ok(()));
        assert!(
            matches!(closed, Outcome::Closed(_)),
            "expected Closed, got {closed:?}"
        );
    }

    fn devices(code: i32, stdout: &str) -> std::io::Result<std::process::Output> {
        use std::os::unix::process::ExitStatusExt;
        Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"adb: cannot connect to daemon".to_vec(),
        })
    }

    #[test]
    fn an_adb_that_did_not_answer_is_not_a_stopped_emulator() {
        let unrun = emulator_listed("emulator-5554", Err(std::io::Error::other("no adb")));
        assert!(
            unrun.as_ref().is_err_and(|e| e.contains("no adb")),
            "expected Err for an adb that did not start, got {unrun:?}"
        );
        let failed = emulator_listed("emulator-5554", devices(1, ""));
        assert!(
            failed.as_ref().is_err_and(|e| e.contains("cannot connect")),
            "expected Err for a non-zero, empty adb devices, got {failed:?}"
        );
        let list = "List of devices attached\nemulator-5556\tdevice\n";
        assert_eq!(
            emulator_listed("emulator-5554", devices(0, list)),
            Ok(false)
        );
        assert_eq!(emulator_listed("emulator-5556", devices(0, list)), Ok(true));
    }

    /// Verbatim from adb, 2026-09-23, `-s emulator-5554` with nothing
    /// attached and with a route that was never opened.
    #[test]
    fn only_a_missing_device_reads_as_a_close_that_already_happened() {
        assert!(device_is_gone("adb: device 'emulator-5554' not found\n"));
        assert!(device_is_gone("error: device offline\n"));
        // A route that is not open is a failure to close, not a device
        // that went away: something opened it and this could not shut
        // it. Reading it as gone would report a clean teardown while
        // the device still holds the route.
        assert!(!device_is_gone("error: listener 'tcp:8080' not found\n"));
        // The empty case is the one that matters: a close that produced
        // no complaint at all must not be read as "the device left".
        assert!(!device_is_gone(""));
    }
}

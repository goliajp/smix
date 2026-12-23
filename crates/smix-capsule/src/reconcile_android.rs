//! The closes reconcile owes an Android device: a reverse route in the
//! adb server, the instrumentation runner, and an emulator smix booted.

use crate::holder_gate::DownError;
use crate::reconcile::{CloseFailure, Outcome};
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
pub(crate) fn remove_reverse_port(
    serial: &str,
    device_port: u16,
    refusal: impl FnOnce() -> Option<String>,
) -> Outcome {
    use smix_adb::forwarding::{ReverseError, ReverseRemoval, remove_reverse};
    if let Err(why) = smix_adb::adb_usable() {
        return Outcome::Failed(CloseFailure::ReverseNotRemoved(ReverseError::NoAdb(why)));
    }
    if let Some(why) = refusal() {
        return Outcome::Refused(why);
    }
    match remove_reverse(serial, device_port) {
        Ok(ReverseRemoval::Removed) => {
            Outcome::Closed(format!("route {serial} tcp:{device_port} removed"))
        }
        Ok(ReverseRemoval::DeviceGone) => Outcome::AlreadyGone(format!(
            "route {serial} tcp:{device_port} went with the device"
        )),
        Err(why) => Outcome::Failed(CloseFailure::ReverseNotRemoved(why)),
    }
}

/// An emulator is stopped the one way that lets it quit cleanly, `emu
/// kill`, and is done when adb no longer lists it. `simctl` has never heard
/// of one: a lease reconcile, and `cleanup`, failed on every emulator smix
/// had booted with "Invalid device".
pub(crate) fn shutdown_emulator(serial: &str, refusal: impl FnOnce() -> Option<String>) -> Outcome {
    use smix_adb::shutdown::{Stop, StopError, stop_if_listed_guarded};
    match stop_if_listed_guarded(serial, refusal) {
        Ok(Stop::Stopped) => Outcome::Closed(format!("emulator {serial} stopped")),
        Ok(Stop::AlreadyStopped) => {
            Outcome::AlreadyGone(format!("emulator {serial} was already stopped"))
        }
        Err(StopError::NotAuthorized(why)) => Outcome::Refused(why),
        Err(why) => Outcome::Failed(CloseFailure::EmulatorNotStopped(why)),
    }
}

/// Stop an Android instrumentation runner.
///
/// Hands off to the same teardown `smix runner down --platform android`
/// performs, which ends the on-device server rather than the host-side
/// client — killing the client would leave the server running and the
/// port still answering. Every call it makes names the serial, which is
/// why the ledger row carries one.
pub(crate) fn stop_android_runner(
    port: u16,
    serial: &str,
    proc: &ProcIdentity,
    refusal: impl Fn() -> Option<String>,
) -> Outcome {
    stop_android_runner_with(port, serial, proc, |target| {
        crate::runner_android::down_with_guarded(target, false, refusal)
            .map_err(|e| e.for_device(target))
    })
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
            return Outcome::Failed(CloseFailure::AndroidRunnerUnread {
                serial: serial.to_string(),
                port,
                error: e,
            });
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
        Err(DownError::Refused { why: e, .. }) => {
            Outcome::Refused(format!("android runner on {serial}:{port}: {e}"))
        }
        Err(DownError::Failed(e)) => Outcome::Failed(CloseFailure::AndroidRunnerNotStopped {
            serial: serial.to_string(),
            port,
            error: e,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_android_down_that_failed_is_not_closed() {
        let me = smix_lease::store::identify_self();
        let failed = stop_android_runner_with(22093, "emulator-6554", &me, |_| {
            Err(DownError::Failed("host port 22094 still forwarded".into()))
        });
        assert!(
            matches!(&failed, Outcome::Failed(t) if t.to_string().contains("22094")),
            "expected Failed, got {failed:?}"
        );
        assert!(!failed.is_clean());
        let closed = stop_android_runner_with(22093, "emulator-6554", &me, |_| Ok(()));
        assert!(
            matches!(closed, Outcome::Closed(_)),
            "expected Closed, got {closed:?}"
        );
    }
}

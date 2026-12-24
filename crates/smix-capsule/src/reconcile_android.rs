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
/// kill`, and is off when adb no longer lists it and its process is gone.
/// One that stays without adb is ended by its process, when the ledger says
/// smix started exactly that one. `simctl` has never heard of an emulator: a
/// lease reconcile, and `cleanup`, failed on every one smix had booted with
/// "Invalid device".
pub(crate) fn shutdown_emulator(serial: &str, refusal: impl Fn() -> Option<String>) -> Outcome {
    use crate::emulator_process::{
        NotOurs, RETURN_WAIT, Settled, end_recorded, may_be_the_recorded, settle,
    };
    use smix_adb::shutdown::{Stop, StopError, listed, stop_if_listed_guarded};
    let left = |why: String| {
        Outcome::Failed(CloseFailure::EmulatorProcessLeft {
            serial: serial.to_string(),
            why,
        })
    };
    let still_listed = || {
        Outcome::Failed(CloseFailure::EmulatorNotStopped(StopError::StillListed {
            serial: serial.to_string(),
        }))
    };
    let leases = match crate::runner::machine_leases() {
        Ok(leases) => leases,
        Err(why) => return left(why),
    };
    let mut quit = false;
    // twice, for one that was away from adb at the first and came back
    for _ in 0..2 {
        // asked once adb has listed it, right before it is told to quit
        let not_ours = std::cell::Cell::new(None);
        let kept = || {
            refusal().or_else(|| {
                let why = may_be_the_recorded(serial, &leases).err()?;
                let said = why.to_string();
                not_ours.set(Some(why));
                Some(said)
            })
        };
        match stop_if_listed_guarded(serial, kept) {
            Ok(Stop::Stopped) => quit = true,
            Ok(Stop::AlreadyStopped) => {}
            Err(StopError::NotAuthorized(said)) => {
                return match not_ours.take() {
                    Some(NotOurs::Another(_)) => Outcome::AlreadyGone(said),
                    Some(NotOurs::Unread(_)) => left(said),
                    None => Outcome::Refused(said),
                };
            }
            Err(why) => return Outcome::Failed(CloseFailure::EmulatorNotStopped(why)),
        }
        let asked = || listed(serial).map_err(|e| e.to_string());
        let waits = |process: &smix_adb::EmulatorProcess| {
            eprintln!(
                "waiting up to {}s for the emulator on {serial} to quit or to return to adb: its \
                 process runs (pid {})",
                RETURN_WAIT.as_secs(),
                process.pid
            );
        };
        match settle(serial, RETURN_WAIT, asked, waits) {
            Ok(Settled::Gone) if quit => {
                return Outcome::Closed(format!("emulator {serial} stopped"));
            }
            Ok(Settled::Gone) => {
                return Outcome::AlreadyGone(format!("emulator {serial} was already stopped"));
            }
            Ok(Settled::Listed) => {}
            Ok(Settled::Runs(process)) => {
                if let Some(why) = refusal() {
                    return Outcome::Refused(why);
                }
                return match end_recorded(serial, &process, &leases, "the shutdown") {
                    Ok((signal, _)) => Outcome::Closed(format!(
                        "emulator {serial}: process {} ended with {signal}; adb did not list it, \
                         so no snapshot was saved",
                        process.pid
                    )),
                    Err(why) => left(why),
                };
            }
            Err(why) => {
                return left(format!(
                    "whether emulator {serial} is off was not read: {why}"
                ));
            }
        }
    }
    still_listed()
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

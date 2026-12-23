use super::*;
use crate::left::Left;
use crate::runner::{CycleError, machine_leases, may_cycle};
use crate::runner_rows::{any_live_on_port_except, pid_and_start, same_process};
use smix_lease::ProcIdentity;
use smix_lease::store::LeaseDir;

/// Restart the runner recorded on `serial`: the instrumentation is stopped and
/// started again on `port`, in a new process on the device, with the app of
/// `opts`, or the one it was brought up for, in front as it is. Unlike an iOS
/// runner this one restarts no server in place. When it cannot be stopped, or
/// a live session other than the caller's holds the device and `opts` does not
/// take it over, nothing is started. The runner stopped is `was`, or without
/// it the one the ledger has when this begins; what is recorded, for the
/// device and for the port, is read again right before the stop.
///
/// # Errors
///
/// Another device is on the port, another runner is recorded, it was not
/// stopped, or was stopped and did not come back.
pub fn cycle(
    root: &Path,
    serial: &str,
    port: u16,
    was: Option<&ProcIdentity>,
    opts: &UpOptions,
) -> Result<(), CycleError> {
    let _phone = smix_target::Phone::known(serial).map(smix_target::Phone::guarded);
    smix_lease::reach::behind(port, serial);
    may_cycle(serial, port)?;
    let leases = machine_leases().map_err(CycleError::NoLedgers)?;
    let beside = any_live_on_port_except(&leases, port, serial).first();
    if let Some(beside) = beside {
        return Err(CycleError::PortShared {
            port,
            message: beside.cycle_refusal(&leases, port, serial),
        });
    }
    let recorded = crate::runner_state::find_android(&leases, serial)
        .map_err(|e| CycleError::RunnerUnread(e.to_string()))?
        .ok_or_else(|| CycleError::DeviceNotRecorded(serial.to_string()))?;
    let was = was.unwrap_or(&recorded.proc);
    let opts = &UpOptions {
        app: opts.app.clone().or(recorded.state.bundle),
        ..opts.clone()
    };
    println!(
        "cycling runner: device={serial} port={port} app={:?}",
        opts.app
    );
    // asked once before the stop, and from then on after it
    let after_the_stop = std::cell::Cell::new(None);
    let not_this_one = || {
        let after = after_the_stop.get().is_some();
        after_the_stop.set(Some(after));
        another_recorded(&leases, serial, port, was).or_else(|| {
            let beside = any_live_on_port_except(&leases, port, serial).first()?;
            Some(if after {
                beside.not_started_again(port, serial)
            } else {
                beside.cycle_refusal(&leases, port, serial)
            })
        })
    };
    down_with_guarded(serial, opts.take_over, not_this_one).map_err(|down| {
        CycleError::AndroidDown(match down {
            AndroidDownError::Refused(why) if after_the_stop.get() == Some(true) => {
                AndroidDownError::Refused(format!("the runner on {serial} was stopped, and {why}"))
            }
            down => down,
        })
    })?;
    up_with_options(root, serial, port, opts).map_err(|up| {
        // one that was taken back says itself what is left of it
        let taken_back = matches!(up, AndroidUpError::TakenBack { .. });
        let error = CycleError::AndroidUp(Box::new(up));
        if taken_back {
            return error;
        }
        CycleError::Left {
            error: Box::new(error),
            left: Left::PreviousRunnerStopped {
                udid: serial.to_string(),
                port,
            },
        }
    })
}

/// Why the runner recorded on `serial` is not the one to stop: there is none
/// on `port`, or it is not `was`. Asked before the stop and after it.
fn another_recorded(
    leases: &LeaseDir,
    serial: &str,
    port: u16,
    was: &ProcIdentity,
) -> Option<String> {
    let changed = match crate::runner_state::find_android(leases, serial) {
        Err(e) => format!("the runner of {serial} was not read ({e})"),
        Ok(None) => format!("no runner is recorded on {serial} any more"),
        Ok(Some(now)) if now.state.port != port => format!(
            "the runner of {serial} is recorded on port {} and not on {port} any more",
            now.state.port
        ),
        Ok(Some(now)) if !same_process(was, &now.proc) => format!(
            "the runner of {serial} is another by now ({}, and it was {})",
            pid_and_start(&now.proc),
            pid_and_start(was)
        ),
        Ok(Some(_)) => return None,
    };
    Some(format!(
        "{changed}: another command changed it while this one was at work, so the cycle went no \
         further and started nothing. `smix lease status --device {serial}` says what is there \
         now; `smix runner up --device {serial} --app <bundle-id>` brings a runner up"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::Resource;
    use smix_lease::store::{add_resource, identify_self};

    #[test]
    fn only_the_runner_the_decision_was_about_is_stopped() {
        const SERIAL: &str = "emulator-6680";
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let me = identify_self();
        let earlier = ProcIdentity {
            started_at: "Thu Jan  1 00:00:00 1970".into(),
            ..me.clone()
        };
        let why = |port, was: &ProcIdentity| another_recorded(&leases, SERIAL, port, was);
        assert!(why(28080, &me).is_some_and(|w| w.contains("no runner is recorded")));
        let row = Resource::AndroidRunner {
            port: 28080,
            serial: SERIAL.into(),
            proc: me.clone(),
            bundle: None,
        };
        add_resource(&leases, SERIAL, row).expect("record it");
        assert_eq!(why(28080, &me), None);
        assert!(why(28081, &me).is_some_and(|w| w.contains("recorded on port 28080")));
        assert!(why(28080, &earlier).is_some_and(|w| w.contains("is another by now")));
    }
}

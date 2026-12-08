//! Boot ownership shared by device lifecycle entry points.

/// Whether this process is the one that turned an emulator on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EmulatorState {
    /// The emulator was stopped.
    WasOff,
    /// The emulator was running before the request.
    AlreadyRunning,
}

/// What to write to the ledger after a boot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BootClaim {
    /// This request started the device.
    ClaimAsOurs,
    /// Preserve any existing boot owner.
    LeaveUnclaimed,
}

/// A device that was already up was turned on by somebody else, and
/// claiming it is how a later teardown comes to stop their work.
pub fn boot_claim(state: EmulatorState) -> BootClaim {
    match state {
        EmulatorState::WasOff => BootClaim::ClaimAsOurs,
        EmulatorState::AlreadyRunning => BootClaim::LeaveUnclaimed,
    }
}

/// What a boot about to be issued would make of `udid`, from whether it
/// was listed as booted. A listing that could not be read stops the boot:
/// claimed as ours, a device somebody else had on is later shut down by
/// our teardown.
fn claim_from(udid: &str, listed: Result<bool, String>) -> Result<BootClaim, String> {
    match listed {
        Ok(was_up) => Ok(boot_claim(if was_up {
            EmulatorState::AlreadyRunning
        } else {
            EmulatorState::WasOff
        })),
        Err(why) => Err(format!(
            "whether {udid} was already on could not be read ({why}), so it was not booted: \
             booted now it would be recorded as smix's, and a later teardown would shut down \
             a device somebody else turned on. `xcrun simctl list devices` shows its state"
        )),
    }
}

/// What a boot about to be issued would make of `udid`. Read before the
/// boot: afterwards the device is running either way.
pub async fn claim_before_boot(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
) -> Result<BootClaim, String> {
    let devices = simctl.list_devices().await;
    let listed = match &devices {
        Ok(rows) => match rows.iter().find(|d| d.udid.eq_ignore_ascii_case(udid)) {
            Some(d) => boot_in_progress(&d.state),
            None => Err("device missing from the simulator list".into()),
        },
        Err(e) => Err(e.to_string()),
    };
    claim_from(udid, listed)
}

fn boot_in_progress(state: &str) -> Result<bool, String> {
    match state {
        "Booted" | "Booting" => Ok(true),
        "Shutdown" => Ok(false),
        state => Err(format!("simulator state is {state:?}")),
    }
}

/// Write the claim to the machine's ledger. A write that fails is said,
/// not fatal: the device is up either way.
pub fn record_simulator_boot(udid: &str, claim: BootClaim) {
    let recorded = crate::runner::machine_leases().and_then(|leases| {
        smix_lease::store::record_boot(&leases, udid, claim == BootClaim::ClaimAsOurs)
            .map_err(|e| e.to_string())
    });
    if let Err(e) = recorded {
        eprintln!("warning: boot not recorded in the device ledger: {e}");
    }
}

/// Boot a simulator, wait for it to finish, and record who turned it on.
///
/// A wait that runs out still records the boot when the device is coming
/// up: this command started it either way, and without the row `smix sim
/// shutdown` refuses a device smix turned on. A simulator's first boot
/// migrates its data and ran past the two minutes given here, which left a
/// running simulator nobody could stop through smix.
pub async fn boot_and_record(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
    wait: std::time::Duration,
) -> Result<BootClaim, String> {
    let claim = claim_before_boot(simctl, udid).await?;
    let e = match simctl.boot_and_wait(udid, wait).await {
        Ok(()) => {
            record_simulator_boot(udid, claim);
            return Ok(claim);
        }
        Err(e) => e,
    };
    match coming_up(simctl, udid).await {
        Ok(true) => {
            record_simulator_boot(udid, claim);
            if claim == BootClaim::LeaveUnclaimed {
                return Err(format!(
                    "{e}: {udid} was already starting or booted before this command; retry after startup"
                ));
            }
            Err(format!(
                "{e}: {udid} is still starting, recorded as booted by this command; \
                 `smix sim boot --device {udid}` again waits for it, `smix sim shutdown --device {udid}` stops it"
            ))
        }
        Ok(false) => Err(e.to_string()),
        Err(why) => Err(format!(
            "{e}; whether {udid} is still starting could not be read ({why}), so the boot \
             was not recorded — `xcrun simctl list devices` shows its state, and \
             `smix sim boot --device {udid}` again records it once it can be read"
        )),
    }
}

async fn coming_up(simctl: &smix_simctl::SimctlClient, udid: &str) -> Result<bool, String> {
    let ds = simctl.list_devices().await.map_err(|e| e.to_string())?;
    Ok(ds.iter().any(|d| {
        d.udid.eq_ignore_ascii_case(udid) && matches!(d.state.as_str(), "Booting" | "Booted")
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_existing_boot_in_progress_is_preserved_and_unknown_states_stop_admission() {
        for state in ["Booted", "Booting"] {
            assert_eq!(
                claim_from("SIM", boot_in_progress(state)),
                Ok(BootClaim::LeaveUnclaimed)
            );
        }
        assert_eq!(
            claim_from("SIM", boot_in_progress("Shutdown")),
            Ok(BootClaim::ClaimAsOurs)
        );
        assert!(
            claim_from("SIM", boot_in_progress("Shutting Down"))
                .is_err_and(|e| e.contains("Shutting Down"))
        );
    }

    #[test]
    fn a_device_already_running_is_not_claimed() {
        assert_eq!(
            boot_claim(EmulatorState::AlreadyRunning),
            BootClaim::LeaveUnclaimed,
            "smix did not turn this one on, and saying otherwise is how a \
             teardown later stops somebody else's work"
        );
    }

    #[test]
    fn a_device_whose_state_cannot_be_read_is_not_booted() {
        let udid = "5A1B2C3D-0000-4000-8000-00000000C1B0";
        match claim_from(udid, Err("simctl list devices exited 1".into())) {
            Err(why) => assert!(
                why.contains(udid)
                    && why.contains("simctl list devices exited 1")
                    && why.contains("xcrun simctl list devices"),
                "{why}"
            ),
            Ok(claim) => panic!(
                "a device whose state could not be read was booted and recorded as {claim:?}"
            ),
        }
        assert_eq!(claim_from(udid, Ok(false)), Ok(BootClaim::ClaimAsOurs));
        assert_eq!(claim_from(udid, Ok(true)), Ok(BootClaim::LeaveUnclaimed));
    }

    #[test]
    fn a_device_this_process_started_is_claimed() {
        assert_eq!(boot_claim(EmulatorState::WasOff), BootClaim::ClaimAsOurs);
    }
}

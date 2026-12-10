//! Boot ownership shared by device lifecycle entry points.

use smix_simctl::DeviceControlError;

/// Why a simulator's state before a boot could not be read.
#[derive(Debug, thiserror::Error)]
pub enum StateUnread {
    /// simctl did not list the simulators.
    #[error("{0}")]
    List(DeviceControlError),
    /// simctl listed them and this one is not among them.
    #[error("device missing from the simulator list")]
    Missing,
    /// simctl names a state that is neither on nor off.
    #[error("simulator state is {0:?}")]
    State(String),
}

/// Why a simulator was not booted, or was and is not known to be up.
#[derive(Debug, thiserror::Error)]
pub enum BootError {
    /// Whether it was already on could not be read, so nothing was booted.
    #[error(
        "whether {udid} was already on could not be read ({why}), so it was not booted: \
         booted now it would be recorded as smix's, and a later teardown would shut down \
         a device somebody else turned on. `xcrun simctl list devices` shows its state"
    )]
    StateUnread {
        /// The simulator.
        udid: String,
        /// What stopped the reading.
        why: StateUnread,
    },
    /// The wait failed and the simulator somebody else started is coming up.
    #[error(
        "{boot}: {udid} was already starting or booted before this command; retry after startup"
    )]
    StartedByAnother {
        /// The simulator.
        udid: String,
        /// What the boot or its wait said.
        boot: DeviceControlError,
    },
    /// The wait failed and the simulator this command started is coming up.
    #[error(
        "{boot}: {udid} is still starting, recorded as booted by this command; \
         `smix sim boot --device {udid}` again waits for it, `smix sim shutdown --device {udid}` stops it"
    )]
    StillStarting {
        /// The simulator.
        udid: String,
        /// What the boot or its wait said.
        boot: DeviceControlError,
    },
    /// The boot failed and the simulator is not coming up.
    #[error(transparent)]
    Boot(DeviceControlError),
    /// The boot failed and whether the simulator is coming up could not be read.
    #[error(
        "{boot}; whether {udid} is still starting could not be read ({list}), so the boot \
         was not recorded — `xcrun simctl list devices` shows its state, and \
         `smix sim boot --device {udid}` again records it once it can be read"
    )]
    StartUnread {
        /// The simulator.
        udid: String,
        /// What the boot or its wait said.
        boot: DeviceControlError,
        /// What stopped the listing.
        list: DeviceControlError,
    },
}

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
fn claim_from(udid: &str, listed: Result<bool, StateUnread>) -> Result<BootClaim, BootError> {
    match listed {
        Ok(was_up) => Ok(boot_claim(if was_up {
            EmulatorState::AlreadyRunning
        } else {
            EmulatorState::WasOff
        })),
        Err(why) => Err(BootError::StateUnread {
            udid: udid.to_string(),
            why,
        }),
    }
}

/// What a boot about to be issued would make of `udid`. Read before the
/// boot: afterwards the device is running either way.
pub async fn claim_before_boot(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
) -> Result<BootClaim, BootError> {
    let listed = match simctl.list_devices().await {
        Ok(rows) => match rows.iter().find(|d| d.udid.eq_ignore_ascii_case(udid)) {
            Some(d) => boot_in_progress(&d.state),
            None => Err(StateUnread::Missing),
        },
        Err(e) => Err(StateUnread::List(e)),
    };
    claim_from(udid, listed)
}

fn boot_in_progress(state: &str) -> Result<bool, StateUnread> {
    match state {
        "Booted" | "Booting" => Ok(true),
        "Shutdown" => Ok(false),
        state => Err(StateUnread::State(state.to_string())),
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
) -> Result<BootClaim, BootError> {
    let claim = claim_before_boot(simctl, udid).await?;
    let boot = match simctl.boot_and_wait(udid, wait).await {
        Ok(()) => {
            record_simulator_boot(udid, claim);
            return Ok(claim);
        }
        Err(e) => e,
    };
    let udid_said = || udid.to_string();
    match coming_up(simctl, udid).await {
        Ok(true) => {
            record_simulator_boot(udid, claim);
            Err(match claim {
                BootClaim::LeaveUnclaimed => BootError::StartedByAnother {
                    udid: udid_said(),
                    boot,
                },
                BootClaim::ClaimAsOurs => BootError::StillStarting {
                    udid: udid_said(),
                    boot,
                },
            })
        }
        Ok(false) => Err(BootError::Boot(boot)),
        Err(list) => Err(BootError::StartUnread {
            udid: udid_said(),
            boot,
            list,
        }),
    }
}

async fn coming_up(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
) -> Result<bool, DeviceControlError> {
    let ds = simctl.list_devices().await?;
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
            assert!(matches!(
                claim_from("SIM", boot_in_progress(state)),
                Ok(BootClaim::LeaveUnclaimed)
            ));
        }
        assert!(matches!(
            claim_from("SIM", boot_in_progress("Shutdown")),
            Ok(BootClaim::ClaimAsOurs)
        ));
        assert!(
            claim_from("SIM", boot_in_progress("Shutting Down")).is_err_and(|e| e
                .to_string()
                .contains("simulator state is \"Shutting Down\""))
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
        let exited = DeviceControlError::non_zero_exit("simctl list devices", 1, "refused");
        let said = exited.to_string();
        match claim_from(udid, Err(StateUnread::List(exited))) {
            Err(why) => assert_eq!(
                why.to_string(),
                format!(
                    "whether {udid} was already on could not be read ({said}), so it was not \
                     booted: booted now it would be recorded as smix's, and a later teardown \
                     would shut down a device somebody else turned on. `xcrun simctl list \
                     devices` shows its state"
                )
            ),
            Ok(claim) => panic!(
                "a device whose state could not be read was booted and recorded as {claim:?}"
            ),
        }
        assert!(matches!(
            claim_from(udid, Ok(false)),
            Ok(BootClaim::ClaimAsOurs)
        ));
        assert!(matches!(
            claim_from(udid, Ok(true)),
            Ok(BootClaim::LeaveUnclaimed)
        ));
    }

    #[test]
    fn a_boot_that_failed_keeps_its_words_whichever_way_it_ended() {
        let udid = "5A1B2C3D-0000-4000-8000-00000000C1B0";
        let boot = || DeviceControlError::Timeout {
            subcommand: "simctl bootstatus".into(),
            ms: 120_000,
        };
        let e = boot().to_string();
        let rows = [
            (
                BootError::StartedByAnother {
                    udid: udid.into(),
                    boot: boot(),
                },
                format!(
                    "{e}: {udid} was already starting or booted before this command; retry after startup"
                ),
            ),
            (
                BootError::StillStarting {
                    udid: udid.into(),
                    boot: boot(),
                },
                format!(
                    "{e}: {udid} is still starting, recorded as booted by this command; \
                     `smix sim boot --device {udid}` again waits for it, `smix sim shutdown --device {udid}` stops it"
                ),
            ),
            (BootError::Boot(boot()), e.clone()),
            (
                BootError::StartUnread {
                    udid: udid.into(),
                    boot: boot(),
                    list: boot(),
                },
                format!(
                    "{e}; whether {udid} is still starting could not be read ({e}), so the boot \
                     was not recorded — `xcrun simctl list devices` shows its state, and \
                     `smix sim boot --device {udid}` again records it once it can be read"
                ),
            ),
        ];
        let mut read = 0;
        for (error, said) in rows {
            assert_eq!(error.to_string(), said);
            read += 1;
        }
        assert_eq!(read, 4);
        assert_eq!(
            StateUnread::Missing.to_string(),
            "device missing from the simulator list"
        );
    }

    #[test]
    fn a_device_this_process_started_is_claimed() {
        assert_eq!(boot_claim(EmulatorState::WasOff), BootClaim::ClaimAsOurs);
    }
}

//! Registry locale enforcement and emulator ledger updates.

use crate::BootClaim;

/// Registry-driven locale enforcement. When the device's registry entry
/// has a `locale`, make the simulator's first AppleLanguages entry match;
/// if it does not, write the preference and reboot once. This covers a
/// simulator that defaulted to a language other than the one the app was
/// built for.
pub(crate) async fn enforce_registered_locale(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    udid: &str,
) -> Result<(), crate::CliError> {
    if let Some(spec) = crate::lookup_registered(device)
        && let Some(desired) = spec.locale.as_ref()
    {
        let current = simctl.current_locale(udid).await.map_err(|e| {
            let said = format!("{device}: its locale could not be read: {e}");
            crate::CliError::tool_said(&e, said)
        })?;
        if current.as_deref() == Some(desired.as_str()) {
            println!("locale: {desired} ok");
        } else {
            eprintln!(
                "locale: enforcing {desired} (current {})",
                current.as_deref().unwrap_or("<unset>")
            );
            simctl
                .set_locale(udid, desired, Some(&desired.replace('-', "_")))
                .await?;
            // Defaults apply at process start — must reboot.
            simctl.shutdown(udid).await?;
            simctl
                .boot_and_wait(udid, std::time::Duration::from_secs(60))
                .await?;
            println!("locale: {desired} enforced + sim re-booted");
        }
    }
    Ok(())
}

/// Record that smix booted (or found running) this emulator, with which
/// AVD it is when that is known. A write that fails is said, not fatal:
/// the device is up either way.
pub(crate) fn record_emulator_boot(
    udid: &str,
    claim: BootClaim,
    identity: Option<smix_lease::Resource>,
) {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return;
    };
    if let Err(e) = smix_lease::store::record_boot(&leases, udid, claim == BootClaim::ClaimAsOurs) {
        eprintln!("warning: boot not recorded in the device ledger: {e}");
    }
    if let Some(row) = identity
        && let Err(e) = smix_lease::store::add_resource(&leases, udid, row)
    {
        eprintln!("warning: which AVD {udid} is was not recorded in the device ledger: {e}");
    }
}

/// Take back a boot record written before a start that never came up.
pub(crate) fn withdraw_emulator_boot(udid: &str) {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return;
    };
    if let Err(e) = smix_lease::store::drop_resource_kind(
        &leases,
        udid,
        &smix_lease::Resource::Booted { by_us: true },
    ) {
        eprintln!("warning: the boot record for {udid} was not withdrawn: {e}");
    }
}

/// The row for an emulator found running as `avd`; `None` when the ledger
/// already names that AVD, whose row may say which process smix started
/// and where its console goes.
pub(crate) fn found_running(udid: &str, avd: String) -> Option<smix_lease::Resource> {
    let named = match smix_capsule::runner::machine_leases() {
        Ok(leases) => match smix_lease::store::read(&leases, udid) {
            Ok(lease) => lease.is_some_and(|lease| {
                lease.known_resources().any(
                    |r| matches!(r, smix_lease::Resource::Emulator { avd: of, .. } if *of == avd),
                )
            }),
            // an unreadable ledger is not written into below either
            Err(_) => false,
        },
        Err(_) => false,
    };
    (!named).then_some(smix_lease::Resource::Emulator {
        avd,
        console_log: None,
        proc: None,
    })
}

/// Write down which process the emulator smix just started is: the one
/// whose command line names the AVD and the port, with its start time.
/// Only a process recorded here may later be ended by its pid.
pub(crate) fn record_emulator_process(udid: &str, avd: &str, console: &std::path::Path) {
    let Some(pid) = started_for(&smix_adb::emulator_processes(), avd, udid) else {
        return;
    };
    let Ok(Some(started)) = smix_lease::holder::identify_checked(pid) else {
        return;
    };
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return;
    };
    let row = smix_lease::Resource::Emulator {
        avd: avd.to_string(),
        console_log: Some(console.display().to_string()),
        proc: Some(started),
    };
    if let Err(e) = smix_lease::store::add_resource(&leases, udid, row) {
        eprintln!("warning: which process {udid} is was not recorded in the device ledger: {e}");
    }
}

/// The emulator process whose command line names exactly this AVD and the
/// port of this serial.
fn started_for(running: &[smix_adb::EmulatorProcess], avd: &str, udid: &str) -> Option<u32> {
    running
        .iter()
        .find(|p| p.avd == avd && p.serial().as_deref() == Some(udid))
        .map(|p| p.pid)
}

#[cfg(test)]
mod tests {
    use super::started_for;
    use smix_lease::procinfo::ProcRow;

    #[test]
    fn the_process_recorded_is_the_one_of_this_avd_on_this_port() {
        let table = [
            (11, "/sdk/emulator/emulator -avd phone -port 5560"),
            (
                12,
                "/sdk/qemu/qemu-system-aarch64-headless -avd phone_2 -port 5556",
            ),
            (
                13,
                "/sdk/qemu/qemu-system-aarch64-headless -avd phone -port 5560 -no-window",
            ),
            (
                14,
                "/sdk/qemu/qemu-system-aarch64-headless -avd tab -port 5558",
            ),
            (15, "/sdk/qemu/qemu-system-aarch64-headless -avd phone"),
        ];
        let running: Vec<_> = table
            .iter()
            .filter_map(|&(pid, cmd)| {
                smix_adb::emulator_process(&ProcRow {
                    pid,
                    ppid: 1,
                    cmd: cmd.to_string(),
                })
            })
            .collect();
        assert_eq!(running.len(), 4, "the launcher is not an emulator");
        assert_eq!(started_for(&running, "phone", "emulator-5560"), Some(13));
        assert_eq!(started_for(&running, "phone_2", "emulator-5556"), Some(12));
        assert_eq!(started_for(&running, "tab", "emulator-5558"), Some(14));
        // this AVD's name is the start of another's, on the other's port
        assert_eq!(started_for(&running, "phone", "emulator-5556"), None);
        // the port of another AVD's emulator
        assert_eq!(started_for(&running, "tab", "emulator-5560"), None);
        assert_eq!(started_for(&running, "pho", "emulator-5560"), None);
    }
}

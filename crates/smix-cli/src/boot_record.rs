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
            crate::CliError::Other(format!("{device}: its locale could not be read: {e}"))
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

//! Who turned a simulator on, read before the boot and written after it.
//!
//! Whether this process brought a device up decides, later, whether smix
//! may shut it down: a device someone else had running is not ours to turn
//! off as the price of cleaning up after ourselves. Every path that boots a
//! simulator asks here, so no path can disagree with another about it —
//! `capsule up` kept its own copy of the rule, read it from how the boot
//! answered (the same either way), and claimed every device it touched.

use crate::{BootClaim, EmulatorState, boot_claim, booted_udids};

/// What a boot about to be issued would make of `udid`. Read before the
/// boot: afterwards the device is running either way.
pub(crate) async fn claim_before_boot(simctl: &smix_simctl::SimctlClient, udid: &str) -> BootClaim {
    let was_up = booted_udids(simctl).await.contains(&udid.to_uppercase());
    boot_claim(if was_up {
        EmulatorState::AlreadyRunning
    } else {
        EmulatorState::WasOff
    })
}

/// Write the claim to the machine's ledger. A write that fails is said,
/// not fatal: the device is up either way.
pub(crate) fn record_simulator_boot(udid: &str, claim: BootClaim) {
    let recorded = smix_capsule::runner::machine_leases().and_then(|leases| {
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
pub(crate) async fn boot_and_record(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
    wait: std::time::Duration,
) -> Result<BootClaim, String> {
    let claim = claim_before_boot(simctl, udid).await;
    match simctl.boot_and_wait(udid, wait).await {
        Ok(()) => {
            record_simulator_boot(udid, claim);
            Ok(claim)
        }
        Err(e) if coming_up(simctl, udid).await => {
            record_simulator_boot(udid, claim);
            Err(format!(
                "{e}: {udid} is still starting, recorded as booted by this command; \
                 `smix sim boot {udid}` again waits for it, `smix sim shutdown {udid}` stops it"
            ))
        }
        Err(e) => Err(e.to_string()),
    }
}

async fn coming_up(simctl: &smix_simctl::SimctlClient, udid: &str) -> bool {
    simctl.list_devices().await.is_ok_and(|ds| {
        ds.iter().any(|d| {
            d.udid.eq_ignore_ascii_case(udid) && matches!(d.state.as_str(), "Booting" | "Booted")
        })
    })
}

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
        let current = simctl.current_locale(udid).await.ok().flatten();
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

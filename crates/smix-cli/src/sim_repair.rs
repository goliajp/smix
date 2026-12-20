//! `smix sim repair`: rebuild a simulator's PosterBoard store.
//!
//! Booting through smix already does this for a simulator that is off. This
//! is for one already running with a store PosterBoard cannot load, which
//! has to be shut down first; that is refused unless smix booted it and
//! nobody holds it, the same rule `smix sim shutdown` follows.

use smix_runner_wire::ReadValue;
use smix_simctl::poster_store;

use crate::CliError;
use crate::device_ownership::{ShutdownVerdict, ownership_of, shutdown_verdict};
use crate::outcome::Verified;
use smix_error::Cause;

/// What was read of the store after the repair.
pub(crate) struct Repaired {
    pub(crate) verified: Verified,
    /// the store is gone from a simulator that is off, with nothing in its
    /// place to read yet
    pub(crate) store_removed: bool,
}

fn repaired(verified: Verified) -> Repaired {
    Repaired {
        verified,
        store_removed: false,
    }
}

/// What a store removed from a simulator that is off reads as: off, the
/// store is only gone, and what PosterBoard writes in its place is not
/// there to read until the simulator has booted; a configuration still
/// there is read otherwise.
fn removed_while_off<T: std::fmt::Display>(udid: &str, left: Option<T>) -> Repaired {
    match left {
        None => Repaired {
            verified: Verified::unread(format!(
                "the store PosterBoard could not load was removed and {udid} is shut down: \
                 PosterBoard writes the new one at the next boot, and until then there is \
                 no store to read"
            )),
            store_removed: true,
        },
        Some(left) => repaired(Verified::differs(
            Cause::Device,
            ReadValue::flag(true),
            format!("the store was removed and a poster configuration is still there: {left}"),
        )),
    }
}

/// Rebuild the store, and say what was read of it afterwards.
pub(crate) async fn repair(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
) -> Result<Repaired, CliError> {
    let data = poster_store::data_dir(udid).ok_or_else(|| {
        CliError::host("HOME is not set, so the simulator's data cannot be found")
    })?;
    let broken = poster_store::broken_posters(&data);
    if broken.is_empty() {
        println!("repair: PosterBoard on {udid} can load its whole store; nothing to do");
        return Ok(repaired(Verified::read_as_asked(&broken)));
    }
    println!(
        "repair: PosterBoard on {udid} cannot load {} poster configuration(s):",
        broken.len()
    );
    for b in &broken {
        println!("  {b}");
    }
    let state = simctl
        .list_devices()
        .await?
        .into_iter()
        .find(|d| d.udid.eq_ignore_ascii_case(udid))
        .map(|d| d.state)
        // its data is here and simctl's list has no such device
        .ok_or_else(|| {
            CliError::said(
                Cause::Device,
                format!("{udid} is not a simulator on this Mac"),
            )
        })?;
    if state == "Shutdown" {
        poster_store::rebuild(&data).map_err(|e| {
            CliError::host(format!(
                "removing the store from {} failed: {e}",
                data.display()
            ))
        })?;
        println!("repaired: {udid} — PosterBoard writes a new store at the next boot");
        return Ok(removed_while_off(
            udid,
            poster_store::broken_posters(&data).first(),
        ));
    }
    if let ShutdownVerdict::Refuse { message } = shutdown_verdict(ownership_of(udid), udid) {
        // smix did not boot it, or another session of this machine holds it
        return Err(CliError::host(format!(
            "the store can only be rebuilt with the simulator off, and {message}\n\
             \x20 once it is off, `smix sim repair --device {udid}` or `smix sim boot --device {udid}` rebuilds it"
        )));
    }
    simctl.shutdown(udid).await?;
    // the boot is what rebuilds: it finds the store broken on a simulator
    // that is off, removes it, and PosterBoard writes a new one
    simctl
        .boot_and_wait(udid, std::time::Duration::from_secs(120))
        .await?;
    let left = poster_store::broken_posters(&data);
    if let Some(first) = left.first() {
        // read back after the reboot: the simulator did not take the change
        let said =
            format!("{udid} was rebooted and PosterBoard still cannot load its store: {first}");
        return Err(CliError::said(Cause::Device, said));
    }
    println!("repaired: {udid} — shut down, store rebuilt, booted again");
    Ok(repaired(Verified::read_as_asked(&left)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::changes;
    use crate::outcome::held::result_fails_on_what_it_read;

    #[test]
    fn a_configuration_still_there_after_the_removal_fails_the_repair() {
        let left = removed_while_off("U", Some("poster.json"));
        assert!(!left.store_removed);
        result_fails_on_what_it_read(changes::SIM_REPAIR.done(None, left.verified), "sim repair");
        assert!(removed_while_off::<&str>("U", None).store_removed);
    }
}

//! `smix sim allow-destructive` and `smix sim revoke-destructive`: whether
//! destructive actions may run on a registered device.

use crate::{CliError, host, load_registry, registry_path, registry_said};
use smix_error::Cause;
use smix_simctl::registry::{
    Consent, MergedRegistry, Refusal, RegisteredSim, Resolved, SimRegistry, Source,
};
use std::path::Path;

/// Allow destructive actions on a physical device, once.
///
/// Simulators are never gated — they can be erased and rebuilt in a
/// minute. A phone cannot, so wiping app data, resetting a keychain
/// or uninstalling on one is refused until this is run. Recorded in
/// the registry rather than confirmed per command: a confirmation
/// that has to be typed every time ends up pasted into a script.
/// `smix sim revoke-destructive` takes it back.
#[derive(clap::Args, Debug)]
pub struct AllowArgs {
    /// Which device this consent is recorded for, by UDID or registry alias.
    #[arg(long)]
    pub device: String,
}

/// Take back `smix sim allow-destructive` from a device.
///
/// Every alias of the device loses the consent, and destructive actions
/// are refused on a physical one until it is allowed again. A device
/// that had none is left as it was, and the command succeeds.
#[derive(clap::Args, Debug)]
pub struct RevokeArgs {
    /// Which device loses the consent, by UDID or registry alias.
    #[arg(long)]
    pub device: String,
}

/// Go on with a device this machine's registry does not hold only when the
/// platform itself calls it a simulator or an emulator. A checkout's book
/// saying so is not enough: it may say it of a phone.
pub(crate) fn only_if_virtual(view: &MergedRegistry, device_ref: &str) -> Result<(), CliError> {
    let Some(row) = view.registry.lookup(device_ref) else {
        return crate::device_resolve::address(device_ref).map(|_| ());
    };
    host::host()
        .platform_calls_it_virtual(&row.udid)
        .map_err(|e| {
            let cause = crate::device_resolve::whose(&e).unwrap_or(Cause::Smix);
            CliError::said(cause, e.to_string())
        })
}

/// Whether the opt-in of the device `alias` names is shown as on: for a
/// phone, the answer a destructive action gets; for a simulator or an
/// emulator, which nothing gates, what is written down.
pub(crate) fn shown(view: &MergedRegistry, alias: &str) -> bool {
    let phone = |row: &RegisteredSim| row.kind.is_physical();
    if view.registry.lookup(alias).is_some_and(phone) {
        return matches!(view.consent(alias), Consent::Allowed(_));
    }
    view.recorded_opt_in(alias)
        .is_some_and(|recorded| recorded.off.is_empty())
}

/// An identifier the writer must use directly, or the reference already
/// in the machine registry's own vocabulary.
fn checkout_device_id(path: &Path, device_ref: &str) -> Result<Option<String>, CliError> {
    let view = load_registry();
    if let Some((book, why)) = view.unread() {
        let said = smix_sdk::consent::unread_registry(book, device_ref, why);
        return Err(CliError::host(said));
    }
    let Resolved { id, alias, source } = view.resolve_ref(device_ref)?;
    let book = match source {
        Source::Checkout(book) => book,
        Source::Literal => return Ok(Some(id)),
        Source::Machine(_) | Source::Named(_) => return Ok(None),
    };
    if SimRegistry::load(path)?
        .all()
        .any(|(_, own)| own.matches_id(&id))
    {
        return Ok(Some(id));
    }
    let row = &view.registry.sims()[&alias];
    Err(CliError::said(
        Cause::Flow,
        format!(
            "{device_ref} is recorded only in {}, a checkout's old book, which smix reads and \
             never writes. An opt-in to destructive actions is given and taken back in this \
             machine's registry, so record the device there first:\n  \
             smix lease migrate\n\
             or\n  \
             smix sim register {alias} --device {id} --kind {}\n\
             Neither brings that book's opt-in along: run `smix sim allow-destructive --device \
             {alias}` afterwards.",
            book.display(),
            crate::outcome::device_kind_word(row.kind)
        ),
    ))
}

pub(crate) fn allow(args: &AllowArgs) -> Result<(), CliError> {
    let path = registry_path()?;
    let allowed = match checkout_device_id(&path, &args.device)? {
        Some(id) => SimRegistry::allow_destructive_by_id(&path, &id),
        None => SimRegistry::allow_destructive(&path, &args.device),
    };
    host::forget();
    let (alias, already) = allowed?;
    // what the registry says when read again, not the write having returned
    let recorded = registry_said::allowed(&alias);
    if !recorded {
        println!(
            "{alias}: the opt-in to destructive actions was written, and not read back as \
             allowed: `smix sim list --registered` says what is recorded"
        );
    } else if already {
        println!("{alias}: destructive actions were already allowed");
    } else {
        println!(
            "{alias}: destructive actions allowed — commands, flows and the SDK may now remove \
             apps and their data from it and change its clipboard, location and photo library, \
             until `smix sim revoke-destructive --device {alias}`"
        );
    }
    if let Consent::Refused(why @ Refusal::ByACheckout { .. }) = load_registry().consent(&alias) {
        eprintln!("note: destructive actions are still refused on {alias} here. {why}");
    }
    Ok(())
}

pub(crate) fn revoke(args: &RevokeArgs) -> Result<(), CliError> {
    let path = registry_path()?;
    let revoked = match checkout_device_id(&path, &args.device)? {
        Some(id) => SimRegistry::revoke_destructive_by_id(&path, &id),
        None => SimRegistry::revoke_destructive(&path, &args.device),
    };
    host::forget();
    let revoked = revoked?;
    let alias = &revoked.alias;
    // what the registry says when read again, not the write having returned
    if registry_said::revoked(alias, revoked.was_allowed) {
        if revoked.taken_from.is_empty() {
            println!("{alias}: destructive actions were not allowed");
        } else {
            println!(
                "{alias}: destructive actions are no longer allowed (taken back from {})",
                revoked.taken_from.join(", ")
            );
        }
    }
    Ok(())
}

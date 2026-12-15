//! `smix sim list --registered`: the devices smix has records for.

use crate::outcome::{device_kind_word, print_read};
use crate::{CliError, destructive_consent, load_registry};

/// The devices smix has records for, and where each record lives.
pub(super) fn cmd_sim_list_registered(json: bool) -> Result<(), CliError> {
    let view = load_registry();
    let machine = smix_simctl::registry::SimRegistry::machine_dir();
    if json {
        let rows = view
            .registry
            .all()
            .map(|(alias, sim)| {
                let mut row = serde_json::json!({
                    "id": sim.udid,
                    "alias": alias,
                    "udid": sim.udid,
                    "name": sim.device_name,
                    "kind": device_kind_word(sim.kind),
                    "runtime": sim.runtime,
                    "destructiveOptIn": destructive_consent::shown(&view, alias),
                    // Where the record is, not just what it says. The
                    // question this command exists to answer is whether
                    // two checkouts see the same devices, and a row
                    // that does not say where it came from cannot
                    // answer it.
                    "scope": match view.unmigrated.get(alias) {
                        Some(p) => serde_json::json!({"checkout": p.display().to_string()}),
                        None => serde_json::json!({"machine": machine.as_ref().map(|m| m.display().to_string())}),
                    },
                });
                // shown when the device has one; a file that does not read is not none
                if let Some(prefix) = crate::stored_prefix::stored(sim.kind, &sim.udid)? {
                    row["runnerBundlePrefix"] = prefix.into();
                }
                Ok(row)
            })
            .collect::<Result<Vec<serde_json::Value>, String>>()
            // a file under this machine's directory that does not read as a prefix
            .map_err(CliError::host)?;
        print_read(true, &crate::outcome::fields!({ "devices": rows }));
        return Ok(());
    }
    if view.registry.sims().is_empty() {
        println!("no devices recorded — `smix sim register <alias> --device <udid>`");
        return Ok(());
    }
    println!(
        "{:<20} {:<40} {:<10} {:<10} DESTRUCTIVE",
        "ALIAS", "UDID", "KIND", "SCOPE"
    );
    for (alias, sim) in view.registry.all() {
        let scope = match view.unmigrated.get(alias) {
            Some(p) => p.display().to_string(),
            None => "machine".to_string(),
        };
        // only a physical device is ever asked
        let destructive = match (
            sim.kind.is_physical(),
            destructive_consent::shown(&view, alias),
        ) {
            (false, _) => "",
            (true, true) => "allowed",
            (true, false) => "refused",
        };
        let row = format!(
            "{:<20} {:<40} {:<10} {scope:<10} {destructive}",
            alias,
            sim.udid,
            format!("{:?}", sim.kind).to_lowercase()
        );
        println!("{}", row.trim_end());
    }
    if !view.unmigrated.is_empty() {
        println!();
        println!(
            "{} record(s) live in a checkout and are invisible from anywhere \
             else — `smix lease migrate` folds them in",
            view.unmigrated.len()
        );
    }
    Ok(())
}

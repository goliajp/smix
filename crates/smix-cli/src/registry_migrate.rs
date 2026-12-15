//! The registry half of `smix lease migrate`: fold per-checkout device
//! registries into this machine's.

use std::path::{Path, PathBuf};

use smix_simctl::registry::{BookRow, MigrationReport, SimRegistry};

use crate::{CliError, registry_path};

/// The `.smix` a `--from` names. Both halves of the migration read it
/// through here, so a checkout is named the same three ways to each: its
/// directory, its `.smix`, or its `.smix/leases`.
pub(crate) fn checkout_smix(from: &Path) -> PathBuf {
    if from.ends_with(".smix") {
        from.to_path_buf()
    } else if let (true, Some(smix)) = (from.ends_with("leases"), from.parent()) {
        smix.to_path_buf()
    } else {
        from.join(".smix")
    }
}

/// The command that gives the opt-in a book had, which is not carried over.
fn allow(row: &BookRow) -> String {
    format!("smix sim allow-destructive --device {}", row.alias)
}

/// The command that takes back what a book refuses and this machine allows.
fn revoke(row: &BookRow) -> String {
    format!("smix sim revoke-destructive --device {}", row.alias)
}

/// What the migration did about the opt-in of each phone, for `--json`.
pub(crate) fn opt_ins(report: &MigrationReport) -> serde_json::Map<String, serde_json::Value> {
    let rows = |rows: &[BookRow], command: fn(&BookRow) -> String| {
        let row = |r: &BookRow| {
            serde_json::json!({
                "alias": r.alias,
                "id": r.udid,
                "book": r.book.display().to_string(),
                "command": command(r),
            })
        };
        rows.iter().map(row).collect::<Vec<_>>()
    };
    crate::outcome::fields!({
        "optInsNotCarried": rows(&report.opt_ins_left, allow),
        "refusalsNotCarried": rows(&report.refusals_left, revoke),
    })
}

fn print_opt_ins(report: &MigrationReport) {
    for row in &report.opt_ins_left {
        println!(
            "  {} is recorded with destructive actions refused: {} allows them, and an opt-in is \
             not carried over. To allow them here: {}",
            row.alias,
            row.book.display(),
            allow(row)
        );
    }
    for row in &report.refusals_left {
        println!(
            "  {} allows destructive actions on this machine, and {} refuses them: unchanged \
             here. To refuse them here: {}",
            row.alias,
            row.book.display(),
            revoke(row)
        );
    }
}

/// Fold per-checkout device registries into this machine's, and what that
/// did.
pub(crate) fn migrate(from: &[PathBuf], dry_run: bool) -> Result<MigrationReport, CliError> {
    let into = registry_path()?;
    let sources: Vec<PathBuf> = if from.is_empty() {
        let cwd = std::env::current_dir()
            .map_err(|e| CliError::host(format!("cannot determine cwd: {e}")))?;
        SimRegistry::discover(&cwd).into_iter().collect()
    } else {
        from.iter().map(|p| checkout_smix(p)).collect()
    };
    if sources.is_empty() {
        println!(
            "nothing to migrate — no .smix registry above {}. \
             Name the checkouts to read with --from <dir>.",
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .display()
        );
        return Ok(MigrationReport::default());
    }
    // Migrating a book into itself would read every row and write it
    // back, which is harmless but reports every device as "already
    // there" and reads like the migration did nothing. Say which one it
    // is instead.
    let sources: Vec<PathBuf> = sources
        .into_iter()
        .filter(|p| {
            if p == &into {
                println!("{} is already the machine registry — skipped", p.display());
                false
            } else {
                true
            }
        })
        .collect();

    // A rehearsal reads the same books and applies the same merge
    // rules; only the write is skipped. Working the answer out a second
    // way would produce a report about the second way.
    let report = if dry_run {
        SimRegistry::migrate_dry_run(&into, &sources)
    } else {
        SimRegistry::migrate(&into, &sources)
    }
    .map_err(|e| CliError::registry_said(&e, format!("migrate: {e}")))?;

    for (path, why) in &report.unreadable {
        eprintln!("  {} could not be read: {why}", path.display());
    }
    for path in &report.empty {
        println!("  {} held no devices", path.display());
    }
    for alias in &report.added {
        println!("  + {alias}");
    }
    for alias in &report.narrowed {
        println!("  ~ {alias} — destructive consent narrowed to the stricter answer");
    }
    print_opt_ins(&report);
    println!(
        "{} device(s) {} in {} ({} already there)",
        report.added.len(),
        if dry_run {
            "would be recorded"
        } else {
            "now recorded"
        },
        into.display(),
        report.unchanged.len()
    );
    if !report.added.is_empty() && !dry_run {
        // The source is deliberately left in place, so the next reader
        // still finds it and still calls it unmigrated. Saying so beats
        // having somebody wonder why the note did not go away.
        println!(
            "the source registries are untouched — delete them yourself once \
             every tree you use has been migrated"
        );
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::checkout_smix;
    use std::path::Path;

    #[test]
    fn a_checkout_is_named_by_its_directory_its_smix_or_its_leases() {
        for from in ["w/app", "w/app/.smix", "w/app/.smix/leases"] {
            assert_eq!(checkout_smix(Path::new(from)), Path::new("w/app/.smix"));
        }
    }
}

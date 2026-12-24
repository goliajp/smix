//! `smix runner install`: put the runner's sources where a build reads them.

use super::whose;
use crate::CliError;
use crate::cmd::host_read_back as read_back;
use smix_runner_sources::RunnerPlatform;
use std::path::Path;

/// `smix runner install --path <dir>`: that directory, replaced whole,
/// the previous tree kept beside it.
pub(super) fn runner_install_into(target: &Path, force: bool) -> Result<(), CliError> {
    // An explicit path is one directory the caller owns:
    // replaced whole, the previous tree kept beside it.
    if !force
        && smix_runner_sources::stamp_is_current(
            smix_runner_sources::read_installed_version(target)
                .map_err(|e| whose::sources(&e, format!("runner install: {e}")))?
                .as_deref(),
        )
    {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).",
            target.display(),
            smix_runner_sources::SOURCES_VERSION
        );
        read_back::runner_installed(target, RunnerPlatform::Ios);
        return Ok(());
    }
    let report = smix_runner_sources::extract_to(target, true)
        .map_err(|e| whose::sources(&e, format!("runner install: {e}")))?;
    let backup_note = report
        .backup
        .as_ref()
        .map(|b| format!(" (previous tree backed up to {})", b.display()))
        .unwrap_or_default();
    // Said out loud rather than done quietly:
    // deleting a directory the user never asked
    // about should not be something they discover
    // from `du`.
    let pruned_note = if report.pruned_backups.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} older backup tree(s), keeping the newest {}.",
            report.pruned_backups.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    println!(
        "runner install: extracted {} files at v{} into {}{}.{}",
        report.file_count,
        report.version_written,
        target.display(),
        backup_note,
        pruned_note
    );
    read_back::runner_installed(target, RunnerPlatform::Ios);
    Ok(())
}

/// `smix runner install` with no path: the tree for this binary's sources
/// under the machine directory, which `runner up` would have extracted
/// anyway. `--force` removes that tree first — only this binary's; other
/// sources' trees, and a build running in one of them, are not touched.
pub(super) fn runner_install_default(
    platform: RunnerPlatform,
    force: bool,
) -> Result<(), CliError> {
    let machine = smix_lease::store::machine_root().ok_or_else(|| {
        CliError::host("runner install: no HOME or XDG_DATA_HOME, so there is no machine directory")
    })?;
    let dir = smix_runner_sources::tree_dir(&machine, platform);
    if force && dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| {
            CliError::host(format!(
                "runner install --force: removing {}: {e}",
                dir.display()
            ))
        })?;
    }
    let ensured = smix_runner_sources::ensure_tree(&machine, platform)
        .map_err(|e| whose::sources(&e, format!("runner install: {e}")))?;
    let pruned_note = if ensured.pruned.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} tree(s) of older sources, keeping the {} most recently used.",
            ensured.pruned.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    if ensured.extracted {
        println!(
            "runner install: extracted v{} into {}.{pruned_note}",
            smix_runner_sources::SOURCES_VERSION,
            ensured.dir.display()
        );
    } else {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).{pruned_note}",
            ensured.dir.display(),
            smix_runner_sources::SOURCES_VERSION
        );
    }
    read_back::runner_installed(&ensured.dir, platform);
    Ok(())
}

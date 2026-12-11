use super::*;

/// Resolve the SmixRunner.xcodeproj path via a 4-step cascade. First
/// match wins:
///
/// 1. `override` — explicit `--runner-project <path>` from CLI. Wins.
/// 2. `$SMIX_RUNNER_PROJECT` env — semi-explicit.
/// 3. Install-shipped default (with auto-sync — see below): this
///    binary's tree under `$XDG_DATA_HOME/smix/runner-sources/ios/` when
///    set, else `~/.local/share/smix/runner-sources/ios/`
/// 4. `<root>/swift-bridge/SmixRunner.xcodeproj` — smix-dev-repo fallback
///    so `cd smix; cargo run --bin smix -- runner up ...` still works
///    from a fresh checkout.
///
/// The install-shipped step is auto-syncing: the tree for this binary's
/// embedded sources (`~/.local/share/smix/runner-sources/ios/<version>-<digest>/`)
/// is extracted when it is not there yet. Each set of sources has a
/// directory of its own, so another smix on the same machine never
/// replaces this one's tree. Without this, `cargo install smix` would
/// ship only the Rust binary and the Swift runner project would silently
/// stay frozen at whatever revision first landed on disk.
///
/// Returns the first existing path, or the last candidate's error
/// (which prints as "runner project missing: `<path>`") so users see the
/// most-likely-intended location.
pub fn resolve_runner_project(
    root: &Path,
    override_path: Option<&Path>,
) -> Result<PathBuf, ProjectMissing> {
    // Explicit override (either --runner-project or $SMIX_RUNNER_PROJECT)
    // is a *strict* override: if set, that path MUST exist; we do NOT
    // silently fall back. This matches unix `--config` conventions —
    // when a user tells you where to look, believe them.
    let explicit_flag = override_path.map(Path::to_path_buf);
    let explicit_env = std::env::var_os("SMIX_RUNNER_PROJECT").map(PathBuf::from);
    if let Some(p) = explicit_flag.or(explicit_env) {
        if p.exists() {
            return Ok(p);
        }
        return Err(ProjectMissing::Named(p));
    }

    // Auto-sync install-shipped sources on version drift. Runs before
    // the existence check so a first-run consumer with an
    // empty ~/.local/share/smix/ gets sources extracted transparently.
    if let Some(machine) = smix_lease::store::machine_root() {
        match ensure_installed_runner_synced(&machine) {
            Ok(SyncOutcome::AlreadyCurrent) => {}
            Ok(SyncOutcome::Extracted { dir, .. }) => {
                eprintln!(
                    "smix-runner: runner sources {} extracted to {}",
                    smix_runner_sources::SOURCES_VERSION,
                    dir.display()
                );
            }
            Err(err) => {
                // Don't fail the whole resolve — fall through to the
                // repo-local candidate. A dev running from the repo
                // still works; a consumer without $HOME hits the same
                // "runner project missing" error they'd have hit before
                // auto-sync existed.
                eprintln!(
                    "smix-runner: auto-sync failed under {}: {err}",
                    machine.display()
                );
            }
        }
    }

    // No explicit override — try install-shipped, then repo-local.
    let candidates: Vec<PathBuf> = std::iter::empty()
        .chain(installed_runner_project())
        .chain(std::iter::once(
            root.join("swift-bridge/SmixRunner.xcodeproj"),
        ))
        .collect();

    for cand in &candidates {
        if cand.exists() {
            return Ok(cand.clone());
        }
    }

    let last = candidates
        .last()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("<no candidates — this should not happen>"));
    Err(ProjectMissing::Installed {
        last,
        tried: candidates,
    })
}

/// Why no runner project was found.
#[derive(Debug, thiserror::Error)]
pub enum ProjectMissing {
    /// The path `--runner-project` or `$SMIX_RUNNER_PROJECT` named does
    /// not exist.
    #[error(
        "runner project missing: {}\n\
         explicit override (--runner-project or $SMIX_RUNNER_PROJECT) \
         does not point to an existing SmixRunner.xcodeproj — \
         fix the path, or unset the override to fall back to \
         install-shipped / repo-local defaults.",
        .0.display()
    )]
    Named(PathBuf),
    /// Nothing was named and none of the places this machine keeps one
    /// has it.
    #[error(
        "runner project missing: {}\n\
         tried:\n{}\n\
         fix: (a) `smix runner install` to populate ~/.local/share/smix/runner-sources/ios/, \
         or (b) pass `--runner-project <path>` on `smix runner up`, \
         or (c) set $SMIX_RUNNER_PROJECT",
        .last.display(),
        listed(.tried)
    )]
    Installed {
        /// The last place looked, the one most likely intended.
        last: PathBuf,
        /// Every place looked, in order.
        tried: Vec<PathBuf>,
    },
}

fn listed(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| format!("  - {}", p.display()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Install-shipped runner *project* path — the SmixRunner.xcodeproj
/// under [`installed_runner_dir`]. Returns `None` when `$HOME` is unset.
fn installed_runner_project() -> Option<PathBuf> {
    installed_runner_dir().map(|d| d.join("SmixRunner.xcodeproj"))
}

/// Install-shipped runner *directory* (parent of SmixRunner.xcodeproj)
/// for this binary's embedded sources:
/// `<machine>/runner-sources/ios/<version>-<digest>/`, where `<machine>`
/// follows XDG basedir (`$XDG_DATA_HOME/smix`, else
/// `~/.local/share/smix`). Returns `None` when `$HOME` is unset (rare).
///
/// Named after the sources, not shared: two binaries on one machine
/// (an installed release, a checkout's build) each have their own and
/// never replace each other's. `~/.local/share/smix/runner/`, the old
/// shared directory, is left to the releases that still use it.
pub fn installed_runner_dir() -> Option<PathBuf> {
    smix_lease::store::machine_root()
        .map(|r| smix_runner_sources::tree_dir(&r, smix_runner_sources::RunnerPlatform::Ios))
}

/// Outcome of an [`ensure_installed_runner_synced`] call.
#[derive(Debug)]
pub enum SyncOutcome {
    /// The tree for these sources was already there — no extract.
    AlreadyCurrent,
    /// The tree was extracted. Callers should emit an info banner.
    Extracted {
        /// Where it went.
        dir: PathBuf,
        /// Trees of other sources the rotation removed.
        pruned: Vec<PathBuf>,
    },
}

/// Ensure the tree for this binary's embedded Swift sources exists under
/// the machine directory `machine`, extracting it when it does not.
/// Idempotent: a second call finds the tree by its stamp.
///
/// This is what keeps the Swift sources in step with the CLI: they are
/// baked into the CLI binary and materialise on the first `smix runner
/// up` of each build — whether the build moved forward, back, or is a
/// checkout's.
pub fn ensure_installed_runner_synced(
    machine: &Path,
) -> Result<SyncOutcome, smix_runner_sources::ExtractError> {
    let ensured =
        smix_runner_sources::ensure_tree(machine, smix_runner_sources::RunnerPlatform::Ios)?;
    Ok(if ensured.extracted {
        SyncOutcome::Extracted {
            dir: ensured.dir,
            pruned: ensured.pruned,
        }
    } else {
        SyncOutcome::AlreadyCurrent
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_project_keeps_its_words_whichever_way_it_was_looked_for() {
        let named = ProjectMissing::Named(PathBuf::from("/x/SmixRunner.xcodeproj"));
        assert_eq!(
            named.to_string(),
            "runner project missing: /x/SmixRunner.xcodeproj\n\
             explicit override (--runner-project or $SMIX_RUNNER_PROJECT) does not point to \
             an existing SmixRunner.xcodeproj — fix the path, or unset the override to fall \
             back to install-shipped / repo-local defaults."
        );
        let installed = ProjectMissing::Installed {
            last: PathBuf::from("made-up-r"),
            tried: vec![PathBuf::from("made-up-i"), PathBuf::from("made-up-r")],
        };
        assert_eq!(
            installed.to_string(),
            "runner project missing: made-up-r\ntried:\n  - made-up-i\n  - made-up-r\n\
             fix: (a) `smix runner install` to populate ~/.local/share/smix/runner-sources/ios/, \
             or (b) pass `--runner-project <path>` on `smix runner up`, \
             or (c) set $SMIX_RUNNER_PROJECT"
        );
    }
}

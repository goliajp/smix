use std::path::{Path, PathBuf};

/// Walk up from `start` to the directory containing `.smix/` — the smix
/// workspace root (same anchor the sim registry lives under).
pub fn workspace_root(start: &Path) -> Option<PathBuf> {
    workspace_root_up_to(start, None)
}

/// [`workspace_root`] that looks no higher than `top`: `None` walks to the
/// filesystem root, `Some(top)` stops after `top` itself.
pub fn workspace_root_up_to(start: &Path, top: Option<&Path>) -> Option<PathBuf> {
    start
        .ancestors()
        .take_while(|d| top.is_none_or(|t| d.starts_with(t)))
        .find(|d| d.join(".smix").is_dir())
        .map(Path::to_path_buf)
}

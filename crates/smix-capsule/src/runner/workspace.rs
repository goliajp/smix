use std::path::{Path, PathBuf};

/// Walk up from `start` to the directory containing `.smix/` — the smix
/// workspace root (same anchor the sim registry lives under).
pub fn workspace_root(start: &Path) -> Option<PathBuf> {
    workspace_root_up_to(start, None)
}

/// [`workspace_root`] that looks no higher than `top`: `None` walks to the
/// filesystem root, `Some(top)` stops after `top` itself.
fn workspace_root_up_to(start: &Path, top: Option<&Path>) -> Option<PathBuf> {
    start
        .ancestors()
        .take_while(|d| top.is_none_or(|t| d.starts_with(t)))
        .find(|d| d.join(".smix").is_dir())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::workspace_root_up_to;
    use std::fs;

    #[test]
    fn workspace_root_walks_up_to_smix_dir() {
        let scratch = tempfile::Builder::new()
            .prefix("smix-runner-ws-")
            .tempdir()
            .unwrap();
        // a `.smix` above the part the test owns stands for `~/.smix`
        fs::create_dir_all(scratch.path().join(".smix")).unwrap();
        let top = scratch.path().join("ws");
        let root = top.join("in");
        fs::create_dir_all(root.join(".smix")).unwrap();
        let nested = root.join("crates/smix-cli");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(workspace_root_up_to(&nested, Some(&top)).unwrap(), root);
        let outside = top.join("out");
        fs::create_dir_all(&outside).unwrap();
        assert_eq!(workspace_root_up_to(&outside, Some(&top)), None);
    }
}

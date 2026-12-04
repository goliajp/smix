/// Shell that says on stderr when the remote smix is another version.
/// `smix --version` prints `smix X.Y.Z (<commit>)`, so only the version is
/// compared; `$S` names the remote smix.
pub(super) fn version_check(ours: &str) -> String {
    format!(
        "v=$($S --version 2>/dev/null); \
         case \"$v\" in \"smix {ours}\"|\"smix {ours} (\"*) ;; \
         *) echo \"note: $(hostname -s) runs ${{v:-no smix}}, this is smix {ours}\" >&2;; esac; "
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// stderr of the version check against a stub that prints `says`
    fn version_note(says: Option<&str>, ours: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("smix");
        if let Some(text) = says {
            std::fs::write(&stub, format!("#!/bin/sh\necho '{text}'\n")).unwrap();
            let mut perm = std::fs::metadata(&stub).unwrap().permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
            std::fs::set_permissions(&stub, perm).unwrap();
        }
        let script = format!("S={}; {}", stub.display(), version_check(ours));
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .output()
            .unwrap();
        String::from_utf8(out.stderr).unwrap()
    }

    #[test]
    fn the_same_version_with_its_commit_says_nothing() {
        assert_eq!(
            version_note(Some("smix 27.0.0 (0123456789ab)"), "27.0.0"),
            ""
        );
        assert_eq!(version_note(Some("smix 27.0.0"), "27.0.0"), "");
    }

    #[test]
    fn another_version_or_no_smix_is_said() {
        let note = version_note(Some("smix 26.16.0"), "27.0.0");
        assert!(
            note.contains("note:") && note.contains("26.16.0"),
            "{note:?}"
        );
        let note = version_note(Some("smix 27.0.1 (0123456789ab)"), "27.0.0");
        assert!(
            note.contains("note:") && note.contains("27.0.1"),
            "{note:?}"
        );
        let note = version_note(None, "27.0.0");
        assert!(note.contains("no smix"), "{note:?}");
    }
}

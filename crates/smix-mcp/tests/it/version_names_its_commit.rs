//! `--version` names the commit the binary was built from.

use std::process::Command;

#[test]
fn version_names_its_commit() {
    let out = Command::new(env!("CARGO_BIN_EXE_smix-mcp"))
        // nothing listens on port 1 and the only adb fails: no adb server
        // of the machine is asked, and none is started
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env_remove("ANDROID_SDK_ROOT")
        .arg("--version")
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "--version exited {:?}", out.status);
    let text = String::from_utf8(out.stdout).expect("utf-8");
    let line = text.lines().next().expect("one line");
    let prefix = format!("smix-mcp {} (", env!("CARGO_PKG_VERSION"));
    let commit = line
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{line:?} is not \"{prefix}<commit>)\""));
    let hex = commit.len() == 12 && commit.chars().all(|c| c.is_ascii_hexdigit());
    assert!(
        hex || commit == "commit unknown",
        "{commit:?} is neither a 12-digit commit nor \"commit unknown\""
    );

    // where this tree is a checkout, the commit must be the one checked out
    let head = Command::new("git")
        .args([
            "-C",
            env!("CARGO_MANIFEST_DIR"),
            "rev-parse",
            "--short=12",
            "HEAD",
        ])
        .output();
    if let Some(head) = head.ok().filter(|h| h.status.success()) {
        let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
        assert_eq!(
            commit, head,
            "built from {commit}, but the checkout is at {head}"
        );
    }
}

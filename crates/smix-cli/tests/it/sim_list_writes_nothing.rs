//! `smix sim list` reads the machine; it does not create it.
//!
//! The watch that keeps a device declared asks `sim list` every 30
//! seconds. Each ask used to create the machine's device registry, so a
//! test that removed its machine directory found it written back.

use std::process::Command;

#[test]
fn listing_devices_creates_no_machine_directory() {
    let root = tempfile::tempdir().unwrap();
    let gone = root.path().join("gone");
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["sim", "list"])
        .env("SMIX_MACHINE_DIR", &gone)
        .output()
        .expect("smix runs");
    assert!(
        !out.stdout.is_empty() || !out.stderr.is_empty(),
        "smix sim list printed nothing, so this test cannot tell it ran"
    );
    let made: Vec<_> = walk(&gone);
    assert!(
        !gone.exists(),
        "smix sim list created {} (status {:?}): {made:?}",
        gone.display(),
        out.status.code()
    );
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|e| {
            let p = e.path();
            let mut v = walk(&p);
            v.push(p);
            v
        })
        .collect()
}

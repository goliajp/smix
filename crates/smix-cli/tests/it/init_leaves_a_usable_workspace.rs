//! Registering the first device has to leave the next command able to run.
//!
//! Device records live on the machine. Creating the checkout's `.smix/`
//! used to be a side effect of writing the registry into it, and when the
//! registry stopped going there, nothing created it: the bootstrap went on
//! reporting success and the very next command answered
//!
//!     no .smix/ workspace found upward from …
//!
//! It was invisible on the machine it was written on, where every tree
//! already had a `.smix/` from before the move. CI found it on a clean
//! runner: `portable corpus tier` registered a device, then failed at
//! `runner up`.
//!
//! So the check is not "did it write a registry" but "can the next command
//! run". `smix sim register` is the bootstrap, and it is what is asked.
//!
//! The directory is made once, where the workspace is: a registration
//! that was refused leaves nothing, and one made below an existing
//! workspace does not start a second workspace inside it.

use std::path::Path;
use std::process::{Command, Output};

fn smix() -> &'static str {
    env!("CARGO_BIN_EXE_smix")
}

fn tmp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "smix-register-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn register(cwd: &Path, machine: &Path, args: &[&str]) -> Output {
    Command::new(smix())
        .args(["sim", "register"])
        .args(args)
        .current_dir(cwd)
        .env("SMIX_MACHINE_DIR", machine)
        .env("HOME", machine)
        .env_remove("SMIX_SIMS_JSON")
        .output()
        .expect("run smix sim register")
}

/// A phone nothing has: a physical device is recorded as given, so this
/// registration succeeds with no device and no simctl or adb to ask.
const A_PHONE: &[&str] = &[
    "first",
    "--device",
    "MADEUP0REGISTER0SERIAL",
    "--kind",
    "physical-android",
];

/// A tree that has never seen smix, and a machine that has not either.
#[test]
fn sim_register_creates_the_checkout_workspace_the_next_command_looks_for() {
    let tree = tmp("tree");
    let machine = tmp("machine");

    let out = register(&tree, &machine, A_PHONE);
    let made_one = tree.join(".smix").is_dir();

    std::fs::remove_dir_all(&tree).ok();
    std::fs::remove_dir_all(&machine).ok();

    assert!(
        out.status.success(),
        "the registration did not succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        made_one,
        "`smix sim register` did not leave a .smix/ in the tree it ran in. \
         That directory is what `runner up` walks up to find, and what a \
         run's traces and runner state go into. Without it, the next \
         command cannot run."
    );
}

/// The identifier has the wrong shape for a simulator, so nothing is
/// registered, and a command that registered nothing made no workspace.
#[test]
fn a_registration_that_was_refused_leaves_nothing_in_the_tree() {
    let tree = tmp("refused-tree");
    let machine = tmp("refused-machine");

    let out = register(&tree, &machine, &["first", "--device", "not-a-udid"]);
    let left: Vec<_> = std::fs::read_dir(&tree)
        .expect("list the tree")
        .map(|e| e.expect("entry").file_name())
        .collect();

    std::fs::remove_dir_all(&tree).ok();
    std::fs::remove_dir_all(&machine).ok();

    assert_eq!(
        out.status.code(),
        Some(1),
        "the registration was not refused: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        left.is_empty(),
        "a refused `smix sim register` left {left:?} in the tree it ran in"
    );
}

/// Below an existing workspace the workspace is the ancestor's. A second
/// `.smix/` in the subdirectory would capture every later command run
/// there and change the key the project's default device is stored under.
#[test]
fn a_registration_below_a_workspace_does_not_start_another_inside_it() {
    let tree = tmp("nested-tree");
    let machine = tmp("nested-machine");
    std::fs::create_dir_all(tree.join(".smix")).unwrap();
    let below = tree.join("apps").join("mobile");
    std::fs::create_dir_all(&below).unwrap();

    let out = register(&below, &machine, A_PHONE);
    let nested = below.join(".smix").exists();

    std::fs::remove_dir_all(&tree).ok();
    std::fs::remove_dir_all(&machine).ok();

    assert!(
        out.status.success(),
        "the registration did not succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !nested,
        "`smix sim register` made a second .smix/ below the workspace it ran in"
    );
}

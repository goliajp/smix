//! A failure's screen goes in through one door.
//!
//! Seven call sites built a failure by collecting ten visible elements and
//! handing them over. The ten were cut at collection, so the total was gone
//! before the failure was made, and on Android the ten were the status bar.
//! `FailureInit::with_screen` takes the list, the total and the windows
//! together; this checks that no site goes round it.

use std::fs;
use std::path::{Path, PathBuf};

const DRIVER: &[(&str, &str)] = &[
    ("smix-driver/src/lib.rs", include_str!("../../src/lib.rs")),
    ("smix-driver/src/aim.rs", include_str!("../../src/aim.rs")),
    (
        "smix-driver/src/android.rs",
        include_str!("../../src/android.rs"),
    ),
    (
        "smix-driver/src/scroll_until.rs",
        include_str!("../../src/scroll_until.rs"),
    ),
];

/// The driver files above, and every `.rs` under `smix-sdk/src`: a site
/// moved into another file of the sdk is still read.
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../smix-sdk/src");
    let mut files = Vec::new();
    walk(&sdk, &mut files);
    files.sort();
    let sdk_files: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let name = format!("smix-sdk/src/{}", f.strip_prefix(&sdk).unwrap().display());
            (name, fs::read_to_string(f).expect("a file of smix-sdk/src"))
        })
        .collect();
    assert!(
        !sdk_files.is_empty() && sdk_files.iter().any(|(_, t)| !t.trim().is_empty()),
        "smix-sdk/src read as nothing from {}",
        sdk.display()
    );
    DRIVER
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .chain(sdk_files)
        .collect()
}

#[test]
fn no_failure_is_handed_a_list_without_its_count() {
    let mut offenders = Vec::new();
    for (name, src) in sources() {
        for (i, line) in src.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") {
                continue;
            }
            if t.starts_with("visible_elements:") {
                offenders.push(format!("{name}:{}: {t}", i + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these build a failure's element list by hand, without the total or the windows — use `.with_screen(screen_facts(&tree, 10))`:\n{}",
        offenders.join("\n")
    );
}

/// The check above reads the driver and the sdk for one spelling. If none of them held
/// a failure at all, it would pass on nothing.
#[test]
fn the_files_it_reads_do_build_failures() {
    let with_screen: usize = sources()
        .iter()
        .map(|(_, s)| s.matches(".with_screen(").count() + s.matches(".with_screen_from(").count())
        .sum();
    assert!(
        with_screen >= 7,
        "expected the seven sites that build a failure from the screen to go through with_screen / with_screen_from; found {with_screen}"
    );
}

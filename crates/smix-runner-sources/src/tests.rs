use super::extract::{install_tree, lock_path_beside};
use std::collections::BTreeMap;
use std::path::Path;

/// A gzipped tarball holding `files`.
fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (name, body) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(body.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        tar.append_data(&mut h, name, body.as_bytes())
            .expect("append to an in-memory tarball");
    }
    tar.into_inner()
        .expect("finish the tarball")
        .finish()
        .expect("finish the gzip stream")
}

fn tree(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(at).expect("read a directory of the tree") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .expect("under root")
                    .display()
                    .to_string();
                out.insert(rel, std::fs::read_to_string(&p).expect("read a file"));
            }
        }
    }
    walk(dir, dir, &mut out);
    out
}

#[test]
fn two_installers_taking_turns_leave_one_version_whole() {
    // The consumer's machine: two builds of smix, each with its own
    // sources, syncing one directory. Whatever the interleaving, the
    // directory must end as exactly one of them, stamp included.
    let a = archive(&[("common.txt", "A"), ("only_a.txt", "a")]);
    let b = archive(&[("common.txt", "B"), ("only_b.txt", "b")]);
    let root = tempfile::tempdir().expect("tempdir");
    let dst = root.path().join("android-runner");

    std::thread::scope(|scope| {
        for i in 0..8 {
            let (bytes, stamp) = if i % 2 == 0 { (&a, "A") } else { (&b, "B") };
            let dst = &dst;
            scope.spawn(move || {
                for _ in 0..5 {
                    install_tree(dst, bytes, ".stamp", stamp, &[])
                        .expect("an install that loses a race still installs");
                }
            });
        }
    });

    let got = tree(&dst);
    let want_a: BTreeMap<String, String> =
        [("common.txt", "A"), ("only_a.txt", "a"), (".stamp", "A\n")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
    let want_b: BTreeMap<String, String> =
        [("common.txt", "B"), ("only_b.txt", "b"), (".stamp", "B\n")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
    assert!(
        got == want_a || got == want_b,
        "the directory is not one version: {got:?}"
    );
    let staging: Vec<_> = std::fs::read_dir(root.path())
        .expect("read the parent")
        .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".staging-"))
        .collect();
    assert!(staging.is_empty(), "scratch left behind: {staging:?}");
}

#[test]
fn an_install_into_a_directory_of_ones_own_keeps_its_lock_there() {
    let root = tempfile::tempdir().expect("tempdir");
    let dst = root.path().join("runner");
    install_tree(&dst, &archive(&[("a.txt", "a")]), ".stamp", "A", &[]).expect("install");
    let lock = lock_path_beside(&dst);
    assert!(
        lock.is_file(),
        "no lock where the installer says it takes one: {}",
        lock.display()
    );
    let mut beside: Vec<_> = std::fs::read_dir(root.path())
        .expect("read the parent")
        .map(|e| e.expect("entry").path())
        .collect();
    beside.sort();
    assert_eq!(beside, [lock, dst], "the tree, its lock, and nothing else");
}

/// An empty directory is nothing to keep: the tree takes its place, and
/// no backup of it is left beside the tree.
#[test]
fn an_install_into_an_empty_directory_backs_nothing_up() {
    let root = tempfile::tempdir().expect("tempdir");
    let dst = root.path().join("runner");
    std::fs::create_dir(&dst).expect("an empty destination");
    install_tree(&dst, &archive(&[("a.txt", "a")]), ".stamp", "A", &[]).expect("install");
    assert_eq!(tree(&dst).get("a.txt").map(String::as_str), Some("a"));
    let mut beside: Vec<_> = std::fs::read_dir(root.path())
        .expect("read the parent")
        .map(|e| e.expect("entry").path())
        .collect();
    beside.sort();
    assert_eq!(
        beside,
        [lock_path_beside(&dst), dst],
        "the tree, its lock, and nothing else"
    );
}

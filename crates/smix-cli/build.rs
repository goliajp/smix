// `--version` names the commit the binary was built from, so builds that
// share a version number can still be told apart. A checkout answers with
// git; a crates.io source package answers with the sha1 that `cargo package`
// recorded; anything else says it does not know.
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn absolute(dir: &Path, path: String) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() { p } else { dir.join(p) }
}

fn from_git(dir: &Path) -> Option<String> {
    let commit = git(dir, &["rev-parse", "--short=12", "HEAD"])?;
    // a worktree's `.git` is a file, so the paths are asked for, not assumed
    let git_dir = absolute(dir, git(dir, &["rev-parse", "--git-dir"])?);
    let common = absolute(dir, git(dir, &["rev-parse", "--git-common-dir"])?);
    println!("cargo:rerun-if-changed={}", git_dir.join("HEAD").display());
    println!(
        "cargo:rerun-if-changed={}",
        common.join("packed-refs").display()
    );
    if let Some(branch) = git(dir, &["symbolic-ref", "-q", "HEAD"]) {
        println!("cargo:rerun-if-changed={}", common.join(branch).display());
    }
    Some(commit)
}

fn from_package(dir: &Path) -> Option<String> {
    let info = std::fs::read_to_string(dir.join(".cargo_vcs_info.json")).ok()?;
    let start = info.find("\"sha1\": \"")? + "\"sha1\": \"".len();
    let sha: String = info[start..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    (sha.len() >= 12).then(|| sha[..12].to_string())
}

fn main() {
    let dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=build.rs");
    let commit = from_git(&dir)
        .or_else(|| from_package(&dir))
        .unwrap_or_else(|| "commit unknown".to_string());
    println!("cargo:rustc-env=SMIX_COMMIT={commit}");
}

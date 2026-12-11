//! Manage virtual devices with the command-line tools of the selected Android SDK.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

/// Why an AVD was not deleted, or its deletion not confirmed.
#[derive(Debug, thiserror::Error)]
pub enum AvdDeleteError {
    /// avdmanager could not be started.
    #[error("could not run avdmanager: {0}")]
    CannotRun(#[source] io::Error),
    /// avdmanager ended in failure.
    #[error("avdmanager did not delete {name:?} ({status}):\n{stderr}{stdout}")]
    Refused {
        /// The AVD's name.
        name: String,
        /// How avdmanager ended.
        status: ExitStatus,
        /// What it wrote to stderr.
        stderr: String,
        /// What it wrote to stdout.
        stdout: String,
    },
    /// Whether one of the AVD's entries is gone could not be read.
    #[error("cannot verify deletion of {}: {source}", path.display())]
    Unverified {
        /// The entry.
        path: PathBuf,
        /// What the system said.
        #[source]
        source: io::Error,
    },
    /// avdmanager ended in success and one of the AVD's entries is there.
    #[error("avdmanager left {} after deleting {name:?}", path.display())]
    Left {
        /// The entry.
        path: PathBuf,
        /// The AVD's name.
        name: String,
    },
}

/// The avdmanager installation paired with the emulator SDK.
pub struct AvdManager {
    binary: PathBuf,
    options: String,
}

impl AvdManager {
    /// Find the SDK's own avdmanager and pin its JVM tools directory.
    pub fn in_sdk(sdk: &Path) -> Option<Self> {
        Some(Self {
            binary: avdmanager_in(sdk)?,
            options: sdk_root_opts(sdk, std::env::var("AVDMANAGER_OPTS").ok().as_deref()),
        })
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.env("AVDMANAGER_OPTS", &self.options);
        cmd
    }

    /// Create the AVD and decline the interactive custom hardware profile.
    pub fn create(
        &self,
        name: &str,
        package: &str,
        profile: &str,
    ) -> io::Result<(ExitStatus, String)> {
        let mut child = self
            .command()
            .args(["create", "avd", "-n", name, "-k", package, "-d", profile])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(b"no\n")?;
        }
        let out = child.wait_with_output()?;
        let mut said = String::from_utf8_lossy(&out.stderr).into_owned();
        said.push_str(&String::from_utf8_lossy(&out.stdout));
        Ok((out.status, said))
    }

    /// Delete a known AVD and check that its index and device directory are gone.
    pub fn delete(&self, name: &str, home: &Path) -> Result<(), AvdDeleteError> {
        let out = self
            .command()
            .args(["delete", "avd", "-n", name])
            .output()
            .map_err(AvdDeleteError::CannotRun)?;
        if !out.status.success() {
            return Err(AvdDeleteError::Refused {
                name: name.to_string(),
                status: out.status,
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            });
        }
        for extension in ["ini", "avd"] {
            let path = home.join(format!("{name}.{extension}"));
            match path.symlink_metadata() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(source) => return Err(AvdDeleteError::Unverified { path, source }),
                Ok(_) => {
                    return Err(AvdDeleteError::Left {
                        path,
                        name: name.to_string(),
                    });
                }
            }
        }
        Ok(())
    }
}
/// The SDK's avdmanager: `cmdline-tools/latest` first, then the highest
/// other version. One on PATH is not used, since it may belong to another
/// SDK and write an AVD pointing at images this one does not have.
fn avdmanager_in(sdk: &Path) -> Option<PathBuf> {
    let tools = sdk.join("cmdline-tools");
    let at = |dir: &Path| Some(dir.join("bin/avdmanager")).filter(|p| p.is_file());
    if let Some(p) = at(&tools.join("latest")) {
        return Some(p);
    }
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&tools)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    // by number: 9.0 is older than 19.0
    let number = |d: &PathBuf| -> Vec<u32> {
        d.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.split('.').map(|p| p.parse().unwrap_or(0)).collect())
            .unwrap_or_default()
    };
    versions.sort_by_key(number);
    versions.iter().rev().find_map(|d| at(d))
}

/// The `AVDMANAGER_OPTS` that make avdmanager work in `sdk`.
///
/// avdmanager takes its SDK from where its own files are, after following
/// symlinks, and ignores `ANDROID_HOME`. A `cmdline-tools/latest` that links
/// to a Homebrew install therefore checks and finds images in Homebrew's
/// SDK, and the AVD it writes names an image the emulator in `sdk` does not
/// have. Its tools directory is a JVM property, and the SDK is two levels
/// above it; a path under `sdk` that is not a symlink keeps it in `sdk`.
/// What the caller had in `AVDMANAGER_OPTS` stays, ahead of this.
fn sdk_root_opts(sdk: &Path, had: Option<&str>) -> String {
    let ours = format!(
        "-Dcom.android.sdkmanager.toolsdir=\"{}\"",
        sdk.join("cmdline-tools").join("smix").display()
    );
    match had.filter(|h| !h.trim().is_empty()) {
        Some(h) => format!("{h} {ours}"),
        None => ours,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn manager_success_requires_both_avd_entries_to_be_gone() {
        let home = tempfile::tempdir().unwrap();
        let manager = AvdManager {
            binary: "/usr/bin/true".into(),
            options: String::new(),
        };
        let directory = home.path().join("sample.avd");
        let index = home.path().join("sample.ini");
        std::fs::create_dir(&directory).unwrap();
        assert!(
            manager
                .delete("sample", home.path())
                .unwrap_err()
                .to_string()
                .contains("sample.avd")
        );
        std::fs::remove_dir(&directory).unwrap();
        std::os::unix::fs::symlink("missing", &index).unwrap();
        assert!(
            manager
                .delete("sample", home.path())
                .unwrap_err()
                .to_string()
                .contains("sample.ini")
        );
        std::fs::remove_file(index).unwrap();
        manager.delete("sample", home.path()).unwrap();
    }

    #[test]
    fn avdmanager_is_kept_in_the_sdk_and_the_callers_options_stay() {
        let sdk = Path::new("/Users/me/sdk");
        let ours = "-Dcom.android.sdkmanager.toolsdir=\"/Users/me/sdk/cmdline-tools/smix\"";
        assert_eq!(sdk_root_opts(sdk, None), ours);
        assert_eq!(sdk_root_opts(sdk, Some(" ")), ours);
        assert_eq!(sdk_root_opts(sdk, Some("-Xmx1g")), format!("-Xmx1g {ours}"));
    }

    #[test]
    fn avdmanager_is_taken_from_latest_then_the_highest_version() {
        let sdk = tempfile::tempdir().unwrap();
        let put = |v: &str| {
            let bin = sdk.path().join("cmdline-tools").join(v).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("avdmanager"), "").unwrap();
            bin.join("avdmanager")
        };
        assert_eq!(avdmanager_in(sdk.path()), None);
        put("9.0");
        let highest = put("19.0");
        assert_eq!(avdmanager_in(sdk.path()), Some(highest));
        let latest = put("latest");
        assert_eq!(avdmanager_in(sdk.path()), Some(latest));
    }
}

//! Taking an app's data off a simulator: the app itself, the files in its
//! container, and the defaults domain the simulator's cfprefsd keeps for it.

use crate::{DeviceControlError, SimctlClient, defaults_key_is_absent, simctl_run};

impl SimctlClient {
    /// `xcrun simctl uninstall <udid> <bundle-id>`, and the app's defaults
    /// domain with it.
    ///
    /// simctl takes the container away but not what cfprefsd holds for the
    /// domain: `defaults read <bundle>` still answered with the old values
    /// after the uninstall, and the next install of the same bundle wrote
    /// them into its fresh container the first time it set a preference, so
    /// a reinstalled app started where the last one left off (iOS 27.0,
    /// 2026-11-30).
    pub async fn uninstall(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["uninstall", udid, bundle_id]).await?;
        self.delete_app_defaults(udid, bundle_id).await?;
        Ok(())
    }

    /// Wipe the app's sandbox on the sim: locate the Data container via
    /// `simctl get_app_container <udid> <bundle> data`, then delete
    /// `Documents`, `Library` and `tmp` inside it. The app remains
    /// installed (no `simctl uninstall`), so the XCUITest binding is
    /// preserved and macOS `ReportCrash` does not misinterpret a missing
    /// install-receipt as a crash.
    ///
    /// The deletion happens here, on the host. A simulator's container
    /// IS a directory on this Mac — `get_app_container` answers with its
    /// host path — so the `simctl spawn <udid> /bin/rm` this used to run
    /// was starting a process inside the simulator to delete files the
    /// caller could already reach. On Xcode 27 it cannot: the runtime
    /// root ships `df` and `launchctl` and nothing else, so spawning
    /// `/bin/rm` exits 111 with `Invalid or missing Program`, and
    /// `launchApp: { clearState: true }` failed with it. (Measured
    /// 2026-09-23 against iOS 27.0 and 26.5; `/bin/echo` fails the same
    /// way, so it is the runtime's contents and not this call's shape.)
    ///
    /// The app's defaults domain goes too, through the simulator's
    /// cfprefsd; see [`Self::delete_app_defaults`].
    pub async fn clear_app_sandbox(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        let raw = simctl_run(&["get_app_container", udid, bundle_id, "data"])
            .await
            .map_err(|e| match e {
                // get_app_container failing IS "not installed" — the
                // subprocess text (`NSPOSIXErrorDomain code=2`) says
                // nothing a flow author can act on.
                DeviceControlError::NonZeroExit { .. } => DeviceControlError::AppNotInstalled {
                    bundle_id: bundle_id.to_string(),
                    udid: udid.to_string(),
                    readings: None,
                },
                other => other,
            })?;
        let container = raw.trim();
        // Before the files: `Library/Preferences` is only cfprefsd's copy,
        // and a domain it still holds would be written back into the
        // emptied container the next time the app sets anything.
        self.delete_app_defaults(udid, bundle_id).await?;
        if container.is_empty() {
            return Err(DeviceControlError::Malformed {
                subcommand: "clear_app_sandbox".into(),
                detail: format!("empty Data container path for bundle {bundle_id}"),
            });
        }
        for path in sandbox_paths(container) {
            // A directory that was never written to is not there, and
            // that is the state this call exists to produce. `rm -rf`
            // read it the same way.
            match std::fs::remove_dir_all(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(DeviceControlError::Malformed {
                        subcommand: "clear_app_sandbox".into(),
                        detail: format!("{path}: {e}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// The parts of the app's sandbox that are on disk: none straight
    /// after [`Self::clear_app_sandbox`], until the app runs again.
    pub async fn app_sandbox_remains(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<Vec<String>, DeviceControlError> {
        let raw = simctl_run(&["get_app_container", udid, bundle_id, "data"]).await?;
        Ok(sandbox_paths(raw.trim())
            .into_iter()
            .filter(|path| std::path::Path::new(path).exists())
            .collect())
    }

    /// Whether the app has a process on the simulator, from the
    /// simulator's launchd: an app is the job labelled
    /// `UIKitApplication:<bundle>[<tag>]…`, listed with its pid while it
    /// runs and with `-` once it has exited.
    pub async fn app_is_running(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<bool, DeviceControlError> {
        let list = simctl_run(&["spawn", udid, "launchctl", "list"]).await?;
        Ok(app_has_a_pid(&list, bundle_id))
    }

    /// Delete the app's whole defaults domain through the simulator's
    /// cfprefsd. `Ok(false)` when there was none, which is the state asked
    /// for.
    ///
    /// Through cfprefsd rather than by removing the plist: it serves the
    /// domain from memory and writes it back, so a file deleted under it
    /// returns. A running app holds its own copy as well, so stop it first.
    pub async fn delete_app_defaults(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<bool, DeviceControlError> {
        match self.spawn_defaults(udid, &["delete", bundle_id]).await {
            Ok(_) => Ok(true),
            Err(DeviceControlError::NonZeroExit { stderr, .. })
                if defaults_key_is_absent(&stderr) =>
            {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }
}

/// The three directories inside an app's Data container that
/// `clearState` empties, as paths on this host.
///
/// `Documents`, `Library` and `tmp` rather than the container itself:
/// the container holds the app's identity for the installed record, and
/// removing it is `uninstall` by another name — which is the pairing
/// that costs the XCUITest binding and raises a crash dialog.
#[doc(hidden)]
pub fn sandbox_paths(container: &str) -> [String; 3] {
    let base = container.trim_end_matches('/');
    [
        format!("{base}/Documents"),
        format!("{base}/Library"),
        format!("{base}/tmp"),
    ]
}

/// Whether `launchctl list` (`pid  status  label` rows) shows a live
/// process for the app's job.
fn app_has_a_pid(list: &str, bundle_id: &str) -> bool {
    let label = format!("UIKitApplication:{bundle_id}[");
    list.lines().any(|l| {
        let mut f = l.split_whitespace();
        let (Some(pid), Some(_status), Some(name)) = (f.next(), f.next(), f.next()) else {
            return false;
        };
        name.starts_with(&label) && pid.parse::<u32>().is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::app_has_a_pid;

    const LIST: &str = "PID\tStatus\tLabel\n\
        412\t0\tUIKitApplication:jp.golia.mailrs[5e1c][rb-legacy]\n\
        -\t0\tUIKitApplication:com.apple.mobilesafari[0d2a][rb-legacy]\n\
        77\t0\tUIKitApplication:jp.golia.mailrs.widget[91aa][rb-legacy]\n";

    #[test]
    fn an_app_runs_only_while_its_own_job_has_a_pid() {
        assert!(app_has_a_pid(LIST, "jp.golia.mailrs"));
        // listed, but exited
        assert!(!app_has_a_pid(LIST, "com.apple.mobilesafari"));
        // a bundle whose id the running one's starts with
        assert!(!app_has_a_pid(LIST, "jp.golia.mail"));
        assert!(!app_has_a_pid(LIST, "jp.golia.absent"));
    }
}

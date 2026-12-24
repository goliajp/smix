use crate::lifecycle_read::Launched;
use crate::*;

mod asking;
mod clear_data;
mod reading;
mod stop;
use crate::lifecycle_read::stop_failed;
pub use clear_data::ClearedApp;

impl App {
    // ---- lifecycle (simctl-bound, requires UDID) ----------------------

    /// Clear the current session's target app data
    /// IN PLACE via cooperative XCUIApplication.terminate() + host
    /// SimctlClient sandbox wipe + cooperative XCUIApplication.launch().
    /// Preserves XCUITest binding and does NOT signal
    /// `com.apple.ReportCrash` — the fix for the "`<app>` quit
    /// unexpectedly" system dialog that both `simctl uninstall + install`
    /// and `simctl terminate + simctl spawn rm` still tripped.
    ///
    /// Requires a Session-Id set on the driver (auto-populated by
    /// `smix run` and by `App::open_session`); errors otherwise.
    /// Requires an iOS driver + UDID (SimctlClient access for the
    /// host-side wipe). Android is not supported yet — Android's
    /// UiAutomator lifecycle differs and needs its own charter.
    pub async fn clear_app_data(&self) -> Result<u64, ExpectationFailure> {
        self.clear_app_data_with_launch(&[], &std::collections::BTreeMap::new())
            .await
    }

    /// Same three-step orchestration as
    /// [`Self::clear_app_data`], but applies caller-supplied
    /// `launchArguments` and `launchEnvironment` to the runner's
    /// cooperative launch step. Unblocks scaffolding like the Expo
    /// SDK 57 dev-launcher server picker that `clearAppData` wipes
    /// from persisted state and can no longer restore via a URL
    /// Example yaml:
    ///
    /// ```yaml
    /// - clearAppData:
    ///     launchArgs: ["-EXInternalMetroPort", "8081"]
    ///     launchEnv:
    ///       EX_DEV_CLIENT_METRO_URL: "http://localhost:8081"
    /// ```
    ///
    /// Empty args + empty env is equivalent to
    /// [`Self::clear_app_data`].
    pub async fn clear_app_data_with_launch(
        &self,
        launch_args: &[String],
        launch_env: &std::collections::BTreeMap<String, String>,
    ) -> Result<u64, ExpectationFailure> {
        let start = std::time::Instant::now();
        let (runner, session_id) = self.clearing_session()?;
        let bundle_id = runner.target_bundle_id().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "clear_app_data: no target bundle id on the client; \
                          pass --app to `smix run`"
                    .into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        self.may("clear_app_sandbox")?;
        self.empty_through_session(runner, &session_id, bundle_id)
            .await?;
        self.launch_through_session(runner, &session_id, launch_args, launch_env)
            .await
            .map_err(|e| clear_data::cleared_and_not_started(bundle_id, None, e))?;
        Ok(start.elapsed().as_millis() as u64)
    }

    pub async fn launch(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .launch(udid, bundle_id)
            .await
            .map(|_| ())
            .map_err(simctl_to_failure)
    }

    pub async fn install(&self, app_path: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .install(udid, app_path)
            .await
            .map_err(simctl_to_failure)
    }

    pub async fn uninstall(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .uninstall(udid, bundle_id)
            .await
            .map_err(simctl_to_failure)
    }

    /// Launch the app with optional state / keychain wipe before launch.
    /// See [`plan_launch_fresh_calls`] for the op sequence semantics.
    /// Returns the warnings produced by the planner (graceful fallback
    /// path is taken when `clear_state=true` but `app_path` is `None`).
    /// The caller should append these warnings to its own collector
    /// (e.g. `RunReport::warnings` in the maestro adapter).
    /// `launch_arguments` is process-level argv (`simctl launch --
    /// <args>`). Empty `&[]` skips argv injection. On Android each two
    /// are a string extra of the intent, a name and its value; an odd
    /// number is refused before the app is touched.
    pub async fn launch_fresh(
        &self,
        bundle_id: &str,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
        launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        let udid = self.require_udid()?;
        let (ops, mut warnings) = self.planned_launch_fresh(clear_state, clear_keychain, app_path);
        self.may_run(&ops)?;
        self.may_be_given(launch_arguments)?;
        for op in &ops {
            match op {
                LaunchFreshOp::Terminate => {
                    warnings.extend(self.stop_before_launch(bundle_id).await?);
                }
                LaunchFreshOp::Uninstall => {
                    self.device
                        .uninstall(udid, bundle_id)
                        .await
                        .map_err(simctl_to_failure)?;
                }
                LaunchFreshOp::Install(path) => {
                    self.device
                        .install(udid, path)
                        .await
                        .map_err(simctl_to_failure)?;
                }
                LaunchFreshOp::PrivacyResetAll => {
                    self.device
                        .privacy_reset_all(udid, bundle_id)
                        .await
                        .map_err(simctl_to_failure)?;
                }
                LaunchFreshOp::SandboxClearInPlace(_) => {
                    // Planner passes empty string; App knows the real
                    // bundle-id already (function arg).
                    self.device
                        .clear_app_sandbox(udid, bundle_id)
                        .await
                        .map_err(simctl_to_failure)?;
                }
                LaunchFreshOp::KeychainReset => {
                    self.device
                        .keychain_reset(udid)
                        .await
                        .map_err(simctl_to_failure)?;
                }
                LaunchFreshOp::Launch => {
                    self.device
                        .launch_with_args(udid, bundle_id, launch_arguments, None)
                        .await
                        .map(|_| ())
                        .map_err(simctl_to_failure)?;
                }
            }
        }
        Ok(warnings)
    }

    /// Apply a permission action to a bundle.
    /// Maps maestro yaml `permissions: { camera: allow|deny|unset }` to simctl
    /// privacy. Sense+act live in core; the adapter only translates
    /// maestro yaml strings to the `PermissionAction` enum.
    pub async fn set_permission(
        &self,
        bundle_id: &str,
        permission: Permission,
        action: PermissionAction,
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .set_permission(udid, bundle_id, permission, action)
            .await
            .map_err(simctl_to_failure)
    }

    /// Typed launch entry: apply permissions in declaration order, then
    /// dispatch to [`Self::launch_fresh`] (when clear_state /
    /// clear_keychain) or a stop and `launch_with_args` (otherwise), and
    /// read the launch back. Maps maestro yaml `launchApp: { ... }` in full
    /// (permissions / arguments / clearState / clearKeychain). Returns the
    /// warnings of the launch, and a read that did not find the app in front
    /// as one more (caller appends to its own collector);
    /// [`Self::launch_and_read`] gives the read itself.
    pub async fn launch_app_with_options(
        &self,
        opts: &LaunchAppOptions,
    ) -> Result<Vec<String>, ExpectationFailure> {
        let Launched { mut warnings, read } = self.launch_and_read(opts).await?;
        if let Err(not) = read.verdict {
            warnings.push(format!(
                "{} was launched and was not read in front: {}",
                opts.bundle_id,
                not.why()
            ));
        }
        Ok(warnings)
    }

    /// Ask the device to stop animating, and refuse if it did not.
    ///
    /// The strength differs by platform and the wording does not paper
    /// over it: Android zeroes three animation scales, which is off;
    /// iOS gets Reduce Motion, which is weaker but is as far as smix
    /// can push without the app under test cooperating. See
    /// `DeviceControl::set_animations_quiet`.
    pub async fn set_animations_quiet(&self, quiet: bool) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .set_animations_quiet(udid, quiet)
            .await
            .map_err(simctl_to_failure)
    }

    /// Delete keys from the target app's persisted
    /// user-defaults store (iOS: NSUserDefaults via `simctl spawn
    /// defaults delete`; Android: unsupported, explicit error).
    /// Contract is "ensure keys absent" — already-absent keys are
    /// success. Terminate the app first: a running process caches its
    /// defaults in-memory and may rewrite keys at exit.
    ///
    /// Motivating case: expo-dev-launcher persists the most recent
    /// deep link and re-delivers it after every JS bundle load;
    /// deleting its storage key between
    /// terminate and relaunch neutralizes the replay at the source.
    pub async fn clear_user_defaults(
        &self,
        bundle_id: &str,
        keys: &[String],
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        for key in keys {
            self.device
                .user_defaults_delete(udid, bundle_id, key)
                .await
                .map_err(simctl_to_failure)?;
        }
        Ok(())
    }

    pub async fn open_url(&self, url: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .open_url(udid, url)
            .await
            .map_err(simctl_to_failure)
    }

    /// Deliver the APNs payload in `apns_json_path` (a JSON object with an
    /// `aps` key) to `bundle_id`: `simctl push` on a simulator; on an
    /// emulator the broadcast the app's debug receiver answers (see the flow
    /// verb `sendPush`). A physical device is refused before anything is sent.
    pub async fn send_push(
        &self,
        bundle_id: &str,
        apns_json_path: &str,
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .send_push(udid, bundle_id, apns_json_path)
            .await
            .map_err(simctl_to_failure)
    }
}

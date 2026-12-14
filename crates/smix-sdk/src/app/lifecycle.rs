use crate::*;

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
        let runner = self.http_runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "clear_app_data: driver has no HTTP runner client".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let session_id = runner
            .session_id()
            .ok_or_else(|| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: "clear_app_data: no session id on the client; \
                              run `smix run` (which auto-opens a session) or \
                              call `App::open_session` first"
                        .into(),
                    ..FailureInit::caused_by(smix_error::Cause::Flow)
                })
            })?
            .to_string();
        let bundle_id = runner
            .target_bundle_id()
            .ok_or_else(|| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: "clear_app_data: no target bundle id on the client; \
                              pass --app to `smix run`"
                        .into(),
                    ..FailureInit::caused_by(smix_error::Cause::Flow)
                })
            })?
            .to_string();
        let udid = self.require_udid()?.to_string();
        // Launch step waits for `.runningForeground`
        // before returning by default. Prevents the caller's next
        // step (or a batch-retry firing another clearAppData) from
        // terminating the app mid-launch, which shows up as
        // `bug_type: 309 exec_terminated_before_ready` .ips writes.
        // The 15 s window is generous for cold RN/Expo
        // bundle load on iOS 26.5 sim.
        let terminate_req = smix_runner_client::SessionAppLifecycleRequest {
            session_id: session_id.clone(),
            ..Default::default()
        };
        let launch_req = smix_runner_client::SessionAppLifecycleRequest {
            session_id: session_id.clone(),
            args: launch_args.to_vec(),
            env: launch_env.clone(),
            wait_for_foreground_ms: Some(15_000),
            // Foreground is not the same as ready: a React Native or Expo
            // app is on screen well before its bundle has rendered anything
            // to touch, so wait for the interactive fingerprint as well.
            // Foreground lands in about 3 s on a cold load; first render can
            // take ten more.
            wait_for_interactive_ms: Some(30_000),
        };
        // Step 1 — cooperative terminate on runner side.
        let term = runner
            .terminate_session_app(&terminate_req)
            .await
            .map_err(|e| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("clear_app_data terminate: {e}"),
                    no_runner_answered: smix_driver::no_runner_answered(&e),
                    runner_hung_up: smix_driver::the_runner_hung_up(&e),
                    ..FailureInit::caused_by(smix_driver::transport_cause(&e))
                })
            })?;
        // The response's `ok` went unread — a failed cooperative
        // terminate (crash fallback answers 200 + ok:false) proceeded
        // straight to the sandbox rm and reported success.
        if !term.ok {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "clear_app_data: the runner reported the cooperative \
                          terminate did not happen (ok:false); refusing to wipe \
                          the sandbox under a live app"
                    .into(),
                hint: Some(
                    "the runner answered ok:false and gave no reason, so whose failure \
                     this is could not be read"
                        .into(),
                ),
                ..FailureInit::caused_by(smix_error::Cause::Unknown)
            }));
        }
        // Step 2 — host-side sandbox wipe. Safe now — the target app
        // was cooperatively terminated via testmanagerd; no
        // ReportCrash signal fired. Uses `simctl spawn <UDID> /bin/rm`
        // via the SimctlClient inside the driver's DeviceControl impl.
        self.device
            .clear_app_sandbox(&udid, &bundle_id)
            .await
            .map_err(simctl_to_failure)?;
        // Step 3 — cooperative launch on runner side. Fresh app
        // instance sees the cleaned sandbox.
        let launched = runner.launch_session_app(&launch_req).await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("clear_app_data launch: {e}"),
                no_runner_answered: smix_driver::no_runner_answered(&e),
                runner_hung_up: smix_driver::the_runner_hung_up(&e),
                ..FailureInit::caused_by(smix_driver::transport_cause(&e))
            })
        })?;
        if !launched.ok {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "clear_app_data: the runner reported the relaunch did \
                          not happen (ok:false) — the app is not running"
                    .into(),
                hint: Some(
                    "the runner answered ok:false and gave no reason, so whose failure \
                     this is could not be read"
                        .into(),
                ),
                ..FailureInit::caused_by(smix_error::Cause::Unknown)
            }));
        }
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

    pub async fn terminate(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .terminate(udid, bundle_id)
            .await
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
    /// <args>`). Empty `&[]` skips argv injection.
    pub async fn launch_fresh(
        &self,
        bundle_id: &str,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
        launch_arguments: &[String],
    ) -> Result<Vec<String>, ExpectationFailure> {
        let udid = self.require_udid()?;
        // Force the uninstall+install path? CLI-injected config wins; a
        // non-CLI caller with no injection falls back to the
        // SMIX_LAUNCH_FRESH_FORCE_REINSTALL env probe. Default is the
        // in-place clear, which preserves the XCUITest binding and does
        // not trip ReportCrash.
        let force_reinstall = self.launch_fresh_force_reinstall.unwrap_or_else(|| {
            std::env::var("SMIX_LAUNCH_FRESH_FORCE_REINSTALL")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        });
        let (ops, mut warnings) =
            plan_launch_fresh_calls_v2(clear_state, clear_keychain, app_path, force_reinstall);
        for op in &ops {
            match op {
                LaunchFreshOp::Terminate => {
                    let note =
                        stop_before_launch::stop_before_launch(&*self.device, udid, bundle_id);
                    warnings.extend(note.await.map_err(simctl_to_failure)?);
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
    /// clear_keychain) or `simctl terminate + launch_with_args`
    /// (otherwise). Maps maestro yaml `launchApp: { ... }` in full
    /// (permissions / arguments / clearState / clearKeychain). Returns
    /// warnings emitted by `launch_fresh` (caller appends to its own
    /// collector).
    pub async fn launch_app_with_options(
        &self,
        opts: &LaunchAppOptions,
    ) -> Result<Vec<String>, ExpectationFailure> {
        let udid = self.require_udid()?;
        let began = std::time::Instant::now();
        for (perm, action) in &opts.permissions {
            self.set_permission(&opts.bundle_id, *perm, *action).await?;
        }
        if !opts.permissions.is_empty() {
            smix_driver::phases::mark("permissions", began);
        }
        let launching = std::time::Instant::now();
        let mut warnings = if opts.clear_state || opts.clear_keychain {
            self.launch_fresh(
                &opts.bundle_id,
                opts.clear_state,
                opts.clear_keychain,
                opts.app_path.as_deref(),
                &opts.arguments,
            )
            .await?
        } else {
            let note = stop_before_launch::stop_before_launch(&*self.device, udid, &opts.bundle_id);
            let warnings = Vec::from_iter(note.await.map_err(simctl_to_failure)?);
            self.device
                .launch_with_args(
                    udid,
                    &opts.bundle_id,
                    &opts.arguments,
                    opts.launch_activity.as_deref(),
                )
                .await
                .map(|_| ())
                .map_err(simctl_to_failure)?;
            warnings
        };
        if !opts.environment.is_empty() {
            self.relaunch_with_environment(udid, opts).await?;
        }
        smix_driver::phases::mark("launch", launching);
        let appearing = std::time::Instant::now();
        // The app was launched here, not through the runner, and XCUITest
        // learns of the new process on its own time: on a slow CI machine
        // the app was in front a second before XCUITest saw it, and the
        // next step's tree read was answered "not running" (a corpus run,
        // 2026-10-11). The launch is done when the runner sees the app.
        // An older runner has no such route and answers 404, and the run
        // goes on as it always did; a transport failure is met again by
        // the next step, which reports it.
        if self.device.platform() == smix_driver::Platform::Ios
            && let Some(runner) = self.http_runner_client()
            && let Ok(seen) = runner.app_launched(&opts.bundle_id).await
            && seen != "running-foreground"
            && seen != "not-asked"
        {
            warnings.push(format!(
                "{} was launched and after 5 s XCUITest sees it as {seen}, not in front",
                opts.bundle_id
            ));
        }
        if self.device.platform() == smix_driver::Platform::Ios {
            smix_driver::phases::mark("appear", appearing);
        }
        if let Some(note) = self.device.take_launch_note(udid).await {
            warnings.push(note);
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
    /// `aps` key) to `bundle_id`: `simctl push` on a simulator; on Android
    /// the broadcast the app's debug receiver answers (see the flow verb
    /// `sendPush`).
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

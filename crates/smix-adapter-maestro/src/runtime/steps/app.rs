//! Launching, stopping, linking to and resetting the app.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    fn expand_push_strings(
        &mut self,
        value: &mut serde_json::Value,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<(), RunError> {
        use serde_json::Value;
        match value {
            Value::String(text) => *text = self.expand_template(text, at, warnings)?,
            Value::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    self.expand_push_strings(item, &format!("{at}[{i}]"), warnings)?;
                }
            }
            Value::Object(fields) => {
                for (key, field) in fields {
                    self.expand_push_strings(field, &format!("{at}.{key}"), warnings)?;
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
        Ok(())
    }

    pub(crate) async fn run_lifecycle_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::KillApp(crate::KillAppArgs { app_id }) => {
                let Some(bundle) = app_id.clone().or_else(|| self.last_bundle.clone()) else {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: "killApp: no app launched yet and no appId given".into(),
                        hint: Some(
                            "launchApp first, or name the bundle: `killApp: com.acme.app`".into(),
                        ),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                };
                let read = self.app.stop_and_read(&bundle).await?;
                self.read_back_as("killApp", &bundle, read.verdict, warnings)
            }
            Step::LaunchApp(crate::LaunchAppArgs {
                app_id,
                clear_state,
                clear_keychain,
                permissions,
                arguments,
                stop_app,
                wait_for_interactive_ms,
                front,
            }) => {
                // Update last_locale from the `-AppleLanguages "(xx)"`
                // pair in arguments, for Selector::LocalizedText desugar.
                // Applies on both stopApp=true (kill+launch) and stopApp=false
                // foreground; in foreground path arguments are ignored by
                // launch (warned below), but we still update locale state
                // because the yaml author's intent was "pin locale" — keep
                // state consistent with what they declared.
                if let Some(lang) = Self::extract_apple_languages(arguments) {
                    self.last_locale = lang;
                }
                if app_id.is_empty() {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: "launchApp: no app id — the step names none, and its flow's \
                                  `app:` was not resolved to one"
                            .into(),
                        hint: Some(
                            "pass --apps-config so `app:` resolves, or name the app: \
                             `launchApp: com.acme.app`"
                                .into(),
                        ),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                }
                if !*stop_app {
                    // maestro `stopApp: false` = foreground resume.
                    // permissions / arguments / clear flags are
                    // meaningless here because foreground does not
                    // restart the process — warn explicitly rather
                    // than dropping them silently.
                    if !permissions.is_empty()
                        || !arguments.is_empty()
                        || *clear_state
                        || *clear_keychain
                    {
                        warnings.push(format!(
                            "launchApp.stopApp=false ignores permissions/arguments/clearState/clearKeychain (foreground path); bundle={app_id}"
                        ));
                    }
                    let read = self
                        .app
                        .foreground_and_read(app_id, front.as_deref())
                        .await?;
                    self.last_bundle = Some(app_id.clone());
                    self.read_back_as("launchApp", app_id, read.verdict, warnings)
                } else {
                    // maestro `stopApp: true` (default) = kill+launch
                    // with optional wipe + args + permissions.
                    let app_path = launch_fresh_app_path_from_env(app_id);
                    let sdk_perms = permissions
                        .iter()
                        .map(|(name, action)| {
                            let perm = parse_permission(name).map_err(RunError::Parse)?;
                            Ok::<_, RunError>((perm, action.to_sdk()))
                        })
                        .collect::<Result<Vec<(Permission, PermissionAction)>, RunError>>()?;
                    let opts = LaunchAppOptions {
                        bundle_id: app_id.clone(),
                        clear_state: *clear_state,
                        clear_keychain: *clear_keychain,
                        arguments: self.launch_arguments(arguments),
                        permissions: sdk_perms,
                        app_path,
                        launch_activity: self.launch_activity.clone(),
                        environment: self.launch_environment(),
                        front: front.clone(),
                    };
                    // `waitForInteractiveMs` on `launchApp` yaml is a
                    // warning-only marker. The
                    // launch-with-options SDK path uses `simctl
                    // launch --args` (host-side, not
                    // session-scoped), so it can't populate the
                    // `/session/launch-app` request field the runner
                    // reads for interactive polling. Consumers who
                    // want interactive gating use the `clearAppData`
                    // yaml verb instead — its SDK path
                    // (`App::clear_app_data_with_launch`) defaults
                    // `wait_for_interactive_ms: Some(30_000)` and
                    // populates `launchAppReachedInteractive` in the
                    // diagnostic dump. Warn so the yaml author knows
                    // this rather than silently doing nothing.
                    if wait_for_interactive_ms.is_some() {
                        warnings.push(format!(
                            "launchApp.waitForInteractiveMs (bundle={app_id}) is a v1.0.16 marker \
                             — the launch pathway is host-side simctl and doesn't route to the \
                             /session/launch-app interactive polling. Use `clearAppData` yaml \
                             (which SDK-defaults `wait_for_interactive_ms: 30000`) to opt into \
                             interactive counter observability."
                        ));
                    }
                    let launched = self.app.launch_and_read(&opts).await?;
                    warnings.extend(launched.warnings);
                    self.last_bundle = Some(app_id.clone());
                    self.read_back_as("launchApp", app_id, launched.read.verdict, warnings)
                }
            }
            Step::OpenLink(url) => {
                let url = self.expand_template(url, "openLink", warnings)?;
                self.app.open_url(&url).await?;
                // iOS 17+ raises a SpringBoard "Open in <App>?"
                // confirmation alert when an external URL (here: simctl
                // openurl) is routed to a registered custom scheme. Host
                // maestro CLI's openLink swallows the popup via the XCUITest
                // SpringBoard handle; smix adapter mirrors that by polling
                // system_popups (a11y tree-via-runner sees the alert even
                // though the host-resolver tree does not) and tapping the
                // first non-cancel button. Without this, every subsequent
                // step blocked behind a popup overlay would race-fail.
                let _ = self.dismiss_open_link_popup().await;
                Ok(RunStepReport::Ok)
            }
            Step::SendPush(payload) => {
                let Some(bundle) = self.last_bundle.clone() else {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: "sendPush: no app to send it to — give the flow an appId".into(),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                };
                let mut json = payload.apns_value(&self.base_dir).map_err(|message| {
                    RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message,
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    }))
                })?;
                self.expand_push_strings(&mut json, "sendPush", warnings)?;
                let file = std::env::temp_dir().join(format!(
                    "smix-push-{}-{}.apns",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or_default()
                ));
                std::fs::write(&file, json.to_string()).map_err(|e| RunError::Io(e.to_string()))?;
                let sent = self.app.send_push(&bundle, &file.to_string_lossy()).await;
                let _ = std::fs::remove_file(&file);
                sent?;
                Ok(RunStepReport::Ok)
            }
            Step::StopApp => {
                match self.last_bundle.clone() {
                    Some(b) => {
                        // an app not running is ended already
                        let read = self.app.stop_and_read(&b).await?;
                        self.read_back_as("stopApp", &b, read.verdict, warnings)
                    }
                    None => {
                        let reason =
                            "stopApp with no last_bundle and empty flow appId; skipped".to_string();
                        warnings.push(reason.clone());
                        Ok(RunStepReport::skipped(reason))
                    }
                }
            }
            _ => unreachable!("run_step routes only app lifecycle steps here"),
        }
    }

    pub(crate) async fn run_app_data_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::ClearAppData(crate::ClearAppDataArgs {
                launch_args,
                launch_env,
            }) => {
                // Session-scoped in-place data clear.
                // Orchestrates: runner cooperative
                // terminate + host sandbox wipe + runner cooperative
                // launch (with caller-supplied launchArgs /
                // launchEnvironment when provided). Preserves
                // XCUITest binding and does not signal ReportCrash.
                //
                // Requires a session to be open (Rust adapter runs
                // through Session-Id from `smix run` auto-session
                // path). AppLike's `clear_app_data_with_launch` on
                // the trait routes through to the SDK
                // `App::clear_app_data_with_launch`.
                self.app
                    .clear_app_data_with_launch(launch_args, launch_env)
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::ClearUserDefaults(crate::ClearUserDefaultsArgs { keys, bundle_id }) => {
                // Host-side per-key NSUserDefaults deletion — the
                // motivating case is neutralizing expo-dev-launcher's
                // deep-link replay. Bundle resolution: explicit
                // `bundleId:` wins, else the flow's resolved app id
                // (seeded into last_bundle at run start).
                let Some(bundle) = bundle_id.clone().or_else(|| self.last_bundle.clone()) else {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: "clearUserDefaults: no target bundle id".into(),
                        hint: Some(
                            "set `bundleId:` on the step, or give the flow an `appId:` header"
                                .into(),
                        ),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                };
                self.app.clear_user_defaults(&bundle, keys).await?;
                Ok(RunStepReport::Ok)
            }
            Step::ResetAppData(crate::ResetAppDataArgs {
                url,
                wait_for,
                timeout_ms,
            }) => {
                // a URL-scheme JS wipe from the host, then the optional
                // `wait_for` signal: unlike ClearAppData the container
                // (dev-launcher cache, preserved keys) survives. Here,
                // not in `App`, because the Metro log tail lives here;
                // the reset counters count timeouts too.
                self.app.reset_app_data_at(url).await?;
                smix_store::telemetry::increment_reset_app_data_total();
                match wait_for {
                    None => {}
                    Some(smix_sdk::ResetAppDataWaitFor::Sleep(ms)) => {
                        tokio::time::sleep(std::time::Duration::from_millis(*ms)).await;
                    }
                    Some(smix_sdk::ResetAppDataWaitFor::LogLinePattern(pattern)) => {
                        let Some(tail) = self.metro_tail.as_ref() else {
                            // Best-effort: no metro log wired.
                            // Sleep 500 ms so the URL propagates —
                            // but say so in the RunReport: "the
                            // caller knew" left no trace that the
                            // completion signal was never awaited.
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            warnings.push(format!(
                                "resetAppData: waitFor.logLinePattern {pattern:?} \
                                 requires --metro-log, which is not configured — \
                                 waited a blind 500ms instead of the signal"
                            ));
                            return Ok(RunStepReport::Ok);
                        };
                        let matcher = smix_metro_log::SignalMatcher::new(pattern, None)
                            .map_err(|e| {
                                RunError::Sdk(smix_sdk::ExpectationFailure::new(
                                    smix_sdk::FailureInit {
                                        code: Some(smix_sdk::FailureCode::DriverError),
                                        message: format!(
                                            "resetAppData.waitFor.logLinePattern invalid regex ({pattern:?}): {e}"
                                        ),
                                        ..smix_sdk::FailureInit::caused_by(smix_sdk::Cause::Flow)
                                    },
                                ))
                            })?;
                        let outcome = tail
                            .await_signal(
                                &matcher,
                                std::time::Duration::from_millis(*timeout_ms),
                                smix_metro_log::Window::LastMs(u64::MAX),
                            )
                            .await;
                        if outcome.is_err() {
                            smix_store::telemetry::increment_reset_app_data_timed_out();
                            return Err(RunError::Sdk(smix_sdk::ExpectationFailure::new(
                                smix_sdk::FailureInit {
                                    code: Some(smix_sdk::FailureCode::Timeout),
                                    message: format!(
                                        "resetAppData: URL fired ({url}) but log-line pattern ({pattern:?}) did not appear on the metro log within {timeout_ms}ms"
                                    ),
                                    ..smix_sdk::FailureInit::caused_by(
                                        smix_sdk::FailureCode::Timeout.usual_cause(),
                                    )
                                },
                            )));
                        }
                    }
                }
                Ok(RunStepReport::Ok)
            }
            Step::ClearState(crate::ClearStateArgs { app_id }) => {
                let Some(bundle) = app_id.clone().or_else(|| self.last_bundle.clone()) else {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: "clearState: no app launched yet and no appId given".into(),
                        hint: Some(
                            "launchApp first, or name the bundle:                              `clearState: { appId: com.acme.app }`"
                                .into(),
                        ),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                };
                let app_path = launch_fresh_app_path_from_env(&bundle);
                let extra = self
                    .app
                    .launch_fresh(&bundle, true, false, app_path.as_deref(), &[])
                    .await?;
                warnings.extend(extra);
                self.last_bundle = Some(bundle);
                Ok(RunStepReport::Ok)
            }
            Step::ClearKeychain => match self.last_bundle.clone() {
                Some(b) => {
                    let app_path = launch_fresh_app_path_from_env(&b);
                    let extra = self
                        .app
                        .launch_fresh(&b, false, true, app_path.as_deref(), &[])
                        .await?;
                    warnings.extend(extra);
                    Ok(RunStepReport::Ok)
                }
                None => {
                    let reason = "clearKeychain with no last_bundle and empty flow appId; skipped"
                        .to_string();
                    warnings.push(reason.clone());
                    Ok(RunStepReport::skipped(reason))
                }
            },
            Step::SetPermissions(crate::SetPermissionsArgs {
                app_id,
                permissions,
            }) => {
                let bundle = match app_id.as_deref() {
                    Some(b) => b.to_string(),
                    None => self.last_bundle.clone().ok_or_else(|| {
                        RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::DriverError),
                            message:
                                "setPermissions: no app launched in this flow — call `launchApp` first, or use `launchApp.permissions` instead"
                                    .into(),
                            suggestions: vec![
                                "Add a `- launchApp: <bundleId>` step before this `setPermissions`".to_string(),
                                "Or move permission setup into `launchApp.permissions`".to_string(),
                            ],
                            ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                        }))
                    })?,
                };
                let sdk_perms = permissions
                    .iter()
                    .map(|(name, action)| {
                        let perm = parse_permission(name).map_err(RunError::Parse)?;
                        Ok::<_, RunError>((perm, action.to_sdk()))
                    })
                    .collect::<Result<Vec<_>, RunError>>()?;
                self.app.set_permissions(&bundle, &sdk_perms).await?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only app data steps here"),
        }
    }
}

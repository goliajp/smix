//! Emptying an app's data where it is and starting the app again. On iOS the
//! runner's session stops and starts it, which keeps the XCUITest binding.

use crate::*;

/// What clearing an app's data came to. The app has been started again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearedApp {
    /// The parts of the app's sandbox still on disk when the wipe was done and
    /// the app not yet started, or why they could not be read; `None` where
    /// nothing outside the app reads its data, as on Android.
    pub left: Option<Result<Vec<String>, String>>,
    /// What the start left to say, and why the app was not read in front.
    pub warnings: Vec<String>,
    /// How long the clear, its read and the start took together.
    pub took: std::time::Duration,
}

/// `e`, which stopped the start of an app whose data had gone by then: that
/// comes first, as nothing brings the data back. `left` is what was read of
/// it on disk.
pub(super) fn cleared_and_not_started(
    bundle_id: &str,
    left: Option<&Result<Vec<String>, String>>,
    mut e: ExpectationFailure,
) -> ExpectationFailure {
    let data = match left {
        None => format!("the data of {bundle_id} is gone"),
        Some(Ok(left)) if left.is_empty() => {
            format!("the data of {bundle_id} is gone, nothing of it was left on disk")
        }
        Some(Ok(left)) => format!(
            "the data of {bundle_id} was cleared, with this still on disk: {}",
            left.join(", ")
        ),
        Some(Err(why)) => format!(
            "the data of {bundle_id} was cleared, what is left of it on disk could not be read \
             ({why})"
        ),
    };
    e.message = format!("{data}, and the app was not started again: {}", e.message);
    e
}

impl App {
    /// The app the runner session of this `App` was opened for; `None` with
    /// no session open. The session stops and starts that app and no other.
    #[must_use]
    pub fn session_app(&self) -> Option<&str> {
        self.http_runner_client()?.session_id()?;
        self.session_app.as_deref()
    }

    /// Empty `bundle_id`'s data, read what is left of it where it can be read,
    /// and start the app again. On Android this also takes back the
    /// permissions the app was granted.
    ///
    /// A physical device is asked for its opt-in before anything is sent.
    ///
    /// # Errors
    ///
    /// The refusal, on iOS a session that is another app's, or what stopped
    /// the clear or the start.
    pub async fn clear_app_data_reading(
        &self,
        bundle_id: &str,
    ) -> Result<ClearedApp, ExpectationFailure> {
        let start = std::time::Instant::now();
        let udid = self.require_udid()?;
        self.may("clear_app_sandbox")?;
        let (left, warnings) = match self.driver.platform() {
            smix_driver::Platform::Ios => {
                let (runner, session_id) = self.clearing_session()?;
                self.is_the_session_s_app(bundle_id)?;
                self.empty_through_session(runner, &session_id, bundle_id)
                    .await?;
                // before the start: an app that runs writes its data again
                let left = match self.device.as_ios_simctl() {
                    Some(simctl) => Some(
                        simctl
                            .app_sandbox_remains(udid, bundle_id)
                            .await
                            .map_err(|e| e.to_string()),
                    ),
                    None => None,
                };
                self.launch_through_session(runner, &session_id, &[], &Default::default())
                    .await
                    .map_err(|e| cleared_and_not_started(bundle_id, left.as_ref(), e))?;
                (left, Vec::new())
            }
            smix_driver::Platform::Android => {
                self.device
                    .clear_app_sandbox(udid, bundle_id)
                    .await
                    .map_err(simctl_to_failure)?;
                let launched = self
                    .start_and_read(bundle_id)
                    .await
                    .map_err(|e| cleared_and_not_started(bundle_id, None, e))?;
                let mut warnings = launched.warnings;
                warnings.extend(launched.read.verdict.err().map(|not| not.why().to_string()));
                (None, warnings)
            }
        };
        Ok(ClearedApp {
            left,
            warnings,
            took: start.elapsed(),
        })
    }

    fn is_the_session_s_app(&self, bundle_id: &str) -> Result<(), ExpectationFailure> {
        let app = self.session_app();
        if app == Some(bundle_id) {
            return Ok(());
        }
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "clear_app_data: the runner's session stops and starts only the app it was \
                 opened for, {}, so {bundle_id} would lose its data while it runs",
                app.unwrap_or("which this App did not open")
            ),
            hint: Some(format!("open a session for {bundle_id} first")),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        }))
    }

    /// The runner and its session, which stop and start the app.
    pub(super) fn clearing_session(
        &self,
    ) -> Result<(&HttpRunnerClient, String), ExpectationFailure> {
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
        Ok((runner, session_id))
    }

    /// Stop the session's app and wipe `bundle_id`'s sandbox.
    pub(super) async fn empty_through_session(
        &self,
        runner: &HttpRunnerClient,
        session_id: &str,
        bundle_id: &str,
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        let terminate_req = smix_runner_client::SessionAppLifecycleRequest {
            session_id: session_id.to_string(),
            ..Default::default()
        };
        let term = runner
            .terminate_session_app(&terminate_req)
            .await
            .map_err(|e| {
                smix_driver::runner_call_failure(format!("clear_app_data terminate: {e}"), None, &e)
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
        // the app was stopped through testmanagerd, which signals no ReportCrash
        self.device
            .clear_app_sandbox(udid, bundle_id)
            .await
            .map_err(simctl_to_failure)
    }

    /// Start the session's app and wait until it can be touched.
    pub(super) async fn launch_through_session(
        &self,
        runner: &HttpRunnerClient,
        session_id: &str,
        launch_args: &[String],
        launch_env: &std::collections::BTreeMap<String, String>,
    ) -> Result<(), ExpectationFailure> {
        // Launch step waits for `.runningForeground`
        // before returning by default. Prevents the caller's next
        // step (or a batch-retry firing another clearAppData) from
        // terminating the app mid-launch, which shows up as
        // `bug_type: 309 exec_terminated_before_ready` .ips writes.
        // The 15 s window is generous for cold RN/Expo
        // bundle load on iOS 26.5 sim.
        let launch_req = smix_runner_client::SessionAppLifecycleRequest {
            session_id: session_id.to_string(),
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
        let launched = runner.launch_session_app(&launch_req).await.map_err(|e| {
            smix_driver::runner_call_failure(format!("clear_app_data launch: {e}"), None, &e)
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
        Ok(())
    }
}

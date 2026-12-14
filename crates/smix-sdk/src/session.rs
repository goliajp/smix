use super::*;

/// Top-level surface for test authors. Mirrors Playwright's `page`
/// deliberately — AI authoring quality is highest when names overlap
/// with corpus the AI was trained on.
///
/// Every method is async — no chaining shortcuts, no fluent builder
/// pattern. One step, one await, one observable side effect.
///
/// State of a runner-side session guard, exposed to consumers via
/// [`Session::state`]. The runner's `X-Sim-Health` response header
/// drives transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SessionState {
    /// All observed signals inside envelope.
    Healthy = 0,
    /// At least one signal degraded (screenshot slow, /health stale).
    Degraded = 1,
    /// Runner is mid-cycle (supervisor auto-restart in progress).
    Cycling = 2,
    /// Runner or a watched subprocess (SimRenderServer / xcodebuild)
    /// is gone.
    Dead = 3,
}

impl SessionState {
    /// Round-trip from the AtomicU8 storage; unknown wire values map
    /// to `Healthy` (optimistic) so a new future state doesn't crash.
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Degraded,
            2 => Self::Cycling,
            3 => Self::Dead,
            _ => Self::Healthy,
        }
    }
}

/// [`App::open_session`]; drop the value or call [`Session::close`] to
/// release. While a session is open the wrapped `App` sends the
/// `Session-Id` header on every request, and the runner uses the
/// session's cached `XCUIApplication` binding — no per-request
/// activation storm.
///
/// The type is deliberately `!Clone` and takes ownership of the
/// `App`. Consumer flow:
///
/// ```ignore
/// use smix_sdk::App;
/// # async fn demo() -> Result<(), smix_sdk::ExpectationFailure> {
/// let udid = std::env::var("SMIX_UDID").expect("SMIX_UDID env var required");
/// let mut app = App::connect_to_runner(22087, Some(&udid)).await?;
/// let mut session = app.open_session("com.example.app", true).await?;
/// session
///     .app_mut()
///     .tap(&smix_sdk::text("Sign In"), smix_sdk::TargetLook::usual())
///     .await?;
/// session.close().await?;
/// # Ok(())
/// # }
/// ```
///
/// If `Session::close` is not called, `Drop` releases the reference
/// but cannot await the network `POST /session/close` — a background
/// task is spawned best-effort. Prefer `close()` explicitly.
pub struct Session {
    /// `Some` until `close()` moves the App out; `None` afterwards.
    /// Every accessor asserts `Some` — using a Session after `close`
    /// panics.
    pub(crate) app: Option<App>,
    pub(crate) session_id: String,
    /// Sim-health state observed via `X-Sim-Health`
    /// response header on the last runner response. Updated
    /// automatically by [`HttpRunnerClient`] when the header is
    /// present; defaults to `Healthy` at open time. Consumers read
    /// via [`Session::state`].
    pub(crate) state: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

impl Session {
    /// Immutable access to the underlying `App`. Every call goes out
    /// with the `Session-Id` header. Panics if called after
    /// [`Session::close`].
    pub fn app(&self) -> &App {
        self.app.as_ref().expect("Session used after close()")
    }

    /// Mutable access to the underlying `App`. Panics if called after
    /// [`Session::close`].
    pub fn app_mut(&mut self) -> &mut App {
        self.app.as_mut().expect("Session used after close()")
    }

    /// The runner-issued session id. Opaque; useful only for logging.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Current sim-health classification observed via
    /// the `X-Sim-Health` response header on the most recent runner
    /// request. `Healthy` at open time (optimistic — the open call
    /// itself succeeded); transitions to `Degraded` / `Cycling` / `Dead`
    /// as the runner emits them.
    pub fn state(&self) -> SessionState {
        SessionState::from_u8(self.state.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Probe the runner's `/session/list` and return
    /// `true` iff this session's id is still known. Consumers wire
    /// this after a `Session::state` transition to `Cycling` or `Dead`
    /// to decide whether to keep using the session (still valid across
    /// the cycle thanks to session persistence) or reopen a fresh one.
    ///
    /// Runner errors return `Err` — treat as "unknown"; consumers
    /// typically bail on that path anyway.
    pub async fn still_valid(&self) -> Result<bool, ExpectationFailure> {
        let app = self.app();
        let runner = app.http_runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "session still_valid: driver has no HTTP runner client".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let resp = runner.list_sessions().await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("session still_valid: {e}"),
                no_runner_answered: smix_driver::no_runner_answered(&e),
                runner_hung_up: smix_driver::the_runner_hung_up(&e),
                ..FailureInit::caused_by(smix_driver::transport_cause(&e))
            })
        })?;
        Ok(resp
            .sessions
            .iter()
            .any(|s| s.session_id == self.session_id))
    }

    /// Clear the session's target app data IN PLACE.
    /// Runner-side does:
    ///
    /// 1. `XCUIApplication.terminate()` on the target (cooperative
    ///    termination via testmanagerd — does NOT signal
    ///    `com.apple.ReportCrash`).
    /// 2. `FileManager` wipe of the app's sandbox subdirectories
    ///    (`Containers/Data/Application/<uuid>/{Documents, Library,
    ///    tmp}`) — install receipt untouched.
    /// 3. `XCUIApplication.launch()` — re-attaches XCUITest binding
    ///    cleanly.
    ///
    /// This replaces the maestro `launchApp: { clearState: true }`
    /// shape that triggered the "`<app>` quit unexpectedly" system dialog
    /// on the iOS 26.5 sim even once `simctl uninstall + install` was
    /// removed. The dialog is eliminated because the terminate path is
    /// cooperative.
    ///
    /// Wraps [`App::clear_app_data`] with session-scoped ergonomics.
    /// The heavy lifting (3-step orchestration + host-side wipe)
    /// lives on `App::clear_app_data` because the UDID + bundle-id +
    /// device + runner are all on `App`; this method is a thin
    /// pass-through consumers can call when they hold a `Session`.
    pub async fn reset_app_data(&self) -> Result<u64, ExpectationFailure> {
        self.app().clear_app_data().await
    }

    /// Instruct the runner to `terminate()` + `launch()`
    /// the session's cached `XCUIApplication` in place. Preserves the
    /// session id and XCUITest binding. Consumers wire this after
    /// observing an app crash (via [`Self::state`] transitioning to
    /// `Degraded`/`Dead` with the runner itself Healthy) to auto-
    /// recover without cycling the runner.
    ///
    /// Returns the wall-clock milliseconds the terminate + launch
    /// cycle took, as reported by the runner.
    pub async fn relaunch_app(&self) -> Result<u64, ExpectationFailure> {
        let app = self.app();
        let runner = app.http_runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "session relaunch_app: driver has no HTTP runner client".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let req = smix_runner_client::SessionRelaunchAppRequest {
            session_id: self.session_id.clone(),
        };
        let resp = runner.relaunch_session_app(&req).await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("session relaunch_app: {e}"),
                no_runner_answered: smix_driver::no_runner_answered(&e),
                runner_hung_up: smix_driver::the_runner_hung_up(&e),
                ..FailureInit::caused_by(smix_driver::transport_cause(&e))
            })
        })?;
        // `ok` went unread here too — a crash-guard fallback is 200 +
        // ok:false and used to report the relaunch as done.
        if !resp.ok {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "session relaunch_app: runner reported ok:false — \
                          the app did not relaunch"
                    .into(),
                hint: Some(
                    "the runner answered ok:false and gave no reason, so whose failure \
                     this is could not be read"
                        .into(),
                ),
                ..FailureInit::caused_by(smix_error::Cause::Unknown)
            }));
        }
        Ok(resp.wall_ms)
    }

    /// Ask the runner to re-issue `.activate()` on the session's
    /// cached binding. Subject to the runner's per-session 2 s rate
    /// limit; when rate-limited returns `Ok(false)`. When the runner
    /// no longer has the session id in its table (evicted / restart)
    /// returns an error.
    pub async fn renew_activation(&self) -> Result<bool, ExpectationFailure> {
        let app = self.app();
        let runner = app.http_runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "session renew_activation: driver has no HTTP runner client".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let req = smix_runner_client::SessionRenewActivationRequest {
            session_id: self.session_id.clone(),
        };
        runner
            .renew_session_activation(&req)
            .await
            .map(|r| r.activated)
            .map_err(|e| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("session renew_activation: {e}"),
                    no_runner_answered: smix_driver::no_runner_answered(&e),
                    runner_hung_up: smix_driver::the_runner_hung_up(&e),
                    ..FailureInit::caused_by(smix_driver::transport_cause(&e))
                })
            })
    }

    /// Release the session — sends `POST /session/close` and clears
    /// the `Session-Id` header from the client. Returns the wrapped
    /// `App` so the caller can keep issuing requests via the legacy
    /// per-request path.
    pub async fn close(mut self) -> Result<App, ExpectationFailure> {
        let mut app = self.app.take().expect("Session::close called twice");
        // Best-effort: an error here means the runner is gone or the
        // session id has already been evicted. Neither is fatal; the
        // client-side header clear is the meaningful action.
        if let Some(runner) = app.http_runner_client() {
            let req = smix_runner_client::SessionCloseRequest {
                session_id: self.session_id.clone(),
            };
            let _ = runner.close_session(&req).await;
        }
        app.driver.set_session_id(None);
        Ok(app)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best-effort clear of the session header. Network
        // `POST /session/close` is skipped — we can't `await` in Drop;
        // prefer explicit `close()` when the release contract matters.
        if let Some(app) = self.app.as_mut() {
            app.driver.set_session_id(None);
        }
    }
}

use crate::*;

/// What `/app/launched` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppLaunched {
    /// XCUITest's word for the app it was asked about.
    pub seen: String,
    /// The bundle the word is about; `None` from a runner that does not
    /// say.
    pub of: Option<String>,
}

impl HttpRunnerClient {
    /// `POST /app/launched` — tell the runner the host just launched
    /// `bundle_id` itself, and wait (up to 5 s) for XCUITest to see `front`
    /// in front, or `bundle_id` when `front` is `None`. Answers the state
    /// XCUITest saw: `running-foreground`, `running-background`,
    /// `not-running`, `unknown`, `not-asked` from a runner that cannot
    /// wait, or `not-answered` when another request held XCUITest until the
    /// runner's bound ([`crate::route_limits::APP_LAUNCHED_MS`]), or for so
    /// much of it that a look not seeing the app in front says nothing; with
    /// the bundle the word is about, which an older runner does
    /// not say.
    pub async fn app_launched(
        &self,
        bundle_id: &str,
        front: Option<&str>,
    ) -> Result<AppLaunched, RunnerTransportError> {
        let mut asked = serde_json::json!({ "bundleId": bundle_id });
        if let Some(front) = front {
            asked["front"] = front.into();
        }
        let said: serde_json::Value = self.json_post("/app/launched", &asked, None).await?;
        let text = |key: &str| said.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        Ok(AppLaunched {
            seen: text("seen").unwrap_or_else(|| "unknown".to_owned()),
            of: text("of"),
        })
    }

    /// `POST /session/open` — reserve a runner-side XCUIApplication
    /// binding and (optionally) activate it once. The returned session
    /// id becomes the `Session-Id` header on subsequent requests via
    /// [`Self::set_session_id`] or a session wrapper.
    pub async fn open_session(
        &self,
        req: &smix_runner_wire::SessionOpenRequest,
    ) -> Result<smix_runner_wire::SessionOpenResponse, RunnerTransportError> {
        self.json_post("/session/open", req, None).await
    }

    /// `POST /session/close` — release a previously-opened session.
    /// Idempotent; closing an unknown session returns `ok = true`.
    pub async fn close_session(
        &self,
        req: &smix_runner_wire::SessionCloseRequest,
    ) -> Result<smix_runner_wire::SessionCloseResponse, RunnerTransportError> {
        self.json_post("/session/close", req, None).await
    }

    /// `POST /session/renew-activation` — re-issue `.activate()` on the
    /// session's cached binding, subject to the runner-side per-session
    /// 5 s rate limit. Escape hatch for consumers that detect drift.
    pub async fn renew_session_activation(
        &self,
        req: &smix_runner_wire::SessionRenewActivationRequest,
    ) -> Result<smix_runner_wire::SessionRenewActivationResponse, RunnerTransportError> {
        self.json_post("/session/renew-activation", req, None).await
    }

    /// `POST /session/close-all` — clear every open
    /// session on the runner. Used by `smix runner cycle` and the
    /// runner-side supervisor to drop stale bindings after a cycle.
    /// Idempotent — closing an empty session table returns
    /// `{ok:true, closed:0}`.
    pub async fn close_all_sessions(
        &self,
    ) -> Result<smix_runner_wire::SessionCloseAllResponse, RunnerTransportError> {
        // No request body — send an empty JSON object.
        self.json_post("/session/close-all", &serde_json::json!({}), None)
            .await
    }

    /// `POST /session/relaunch-app` — instruct the runner
    /// to `terminate()` + `launch()` the session's cached
    /// `XCUIApplication` binding IN PLACE. Preserves session id and
    /// XCUITest binding; recovers from a downstream app crash without
    /// cycling the runner.
    pub async fn relaunch_session_app(
        &self,
        req: &smix_runner_wire::SessionRelaunchAppRequest,
    ) -> Result<smix_runner_wire::SessionRelaunchAppResponse, RunnerTransportError> {
        self.json_post("/session/relaunch-app", req, None).await
    }

    /// `POST /session/list` — enumerate every session
    /// currently known to the runner. Useful for diagnostics + the
    /// supervisor + SDK `Session::still_valid()` probe after a cycle.
    pub async fn list_sessions(
        &self,
    ) -> Result<smix_runner_wire::SessionListResponse, RunnerTransportError> {
        self.json_post("/session/list", &serde_json::json!({}), None)
            .await
    }

    /// `POST /session/terminate-app` — cooperative
    /// `XCUIApplication.terminate()` on the session's cached binding
    /// via testmanagerd (NOT `simctl terminate` SIGKILL). Does not
    /// signal `com.apple.ReportCrash`. Paired with
    /// [`Self::launch_session_app`] and a host-side
    /// `SimctlClient::clear_app_sandbox` invocation to implement the
    /// `Session::reset_app_data` orchestration that eliminates the
    /// app's "quit unexpectedly" system dialog.
    pub async fn terminate_session_app(
        &self,
        req: &smix_runner_wire::SessionAppLifecycleRequest,
    ) -> Result<smix_runner_wire::SessionAppLifecycleResponse, RunnerTransportError> {
        self.json_post("/session/terminate-app", req, None).await
    }

    /// `POST /session/launch-app` — cooperative
    /// `XCUIApplication.launch()` on the session's cached binding.
    /// Companion of [`Self::terminate_session_app`].
    pub async fn launch_session_app(
        &self,
        req: &smix_runner_wire::SessionAppLifecycleRequest,
    ) -> Result<smix_runner_wire::SessionAppLifecycleResponse, RunnerTransportError> {
        self.json_post("/session/launch-app", req, None).await
    }

    /// `POST /diagnostic/dump` — one-shot post-mortem
    /// snapshot of the runner's runtime state. Bundles the recent
    /// subprocess ring buffer, open sessions, sim-health state,
    /// supervisor pid, and uptime. `smix diagnostic dump` calls this
    /// then pretty-prints.
    ///
    /// Legacy runners return 404; consumers can
    /// gracefully fall back to the client-side ring buffer only.
    pub async fn diagnostic_dump(
        &self,
    ) -> Result<smix_runner_wire::DiagnosticDumpResponse, RunnerTransportError> {
        self.json_post("/diagnostic/dump", &serde_json::json!({}), None)
            .await
    }

    /// `GET /probe?app=` — what the app under test says about itself.
    ///
    /// A transport failure is not "no probe": the runner may be gone, and
    /// telling a caller "this app has no probe" when the truth is "nothing
    /// answered" sends them to edit a build file over a dead port.
    pub async fn probe_status(&self, app: &str) -> Result<ProbeStatus, RunnerTransportError> {
        // `json_get` builds its own query from `include`, and this route
        // takes a different one. Passing the whole thing as the endpoint is
        // what the url builder does with `None` anyway.
        let said: ProbeSaid = self.json_get(&format!("/probe?app={app}"), None).await?;
        Ok(said.status())
    }
}

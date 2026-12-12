use crate::*;

impl HttpRunnerClient {
    /// Wire-level transport retry for a request that failed on the way.
    /// Server-side `5xx` / `NonJsonBody` are NOT retried here: those are
    /// semantic responses, retried (or not) by callers like `driver.find`'s
    /// 500 retry loop or `driver.wait_for`'s selector poll.
    ///
    /// What may be sent again depends on whether it could have arrived —
    /// see [`send_again`]. This used to resend on `is_request()` as well,
    /// described as failures "before any bytes leave the local socket".
    /// reqwest files its whole-request timeout there too, and a connection
    /// closed after the request was written, so a slow runner was asked to
    /// type the same text again: `mocmock@…` for `mock@…` on an emulator
    /// under load (2026-09-25).
    ///
    /// Budget: 3 attempts total (1 initial + 2 retries) × `TRANSPORT_BACKOFF_MS`
    /// between attempts. Retries only fire on actual failure.
    pub(crate) async fn send_with_retry<F>(
        &self,
        endpoint: &str,
        replay: Replay,
        builder_fn: F,
    ) -> Result<reqwest::Response, RunnerTransportError>
    where
        F: Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    {
        // Preflight: if liveness is enabled and previously observed the
        // runner died, short-circuit until the caller resets it (via a
        // successful direct `/health`).
        if let Some(err) = self.preflight_port_owner().await {
            return Err(err);
        }
        if let Some(err) = self.preflight_liveness() {
            return Err(err);
        }
        let _span = smix_timing::span_with(|| format!("http {endpoint}"));
        let mut attempts_left = TRANSPORT_MAX_ATTEMPTS;
        // the last try that failed other than by this side's wait running out
        let mut otherwise = None;
        loop {
            attempts_left -= 1;
            let request = builder_fn(&self.client);
            // A route whose own waits are fixed is waited for that long; one
            // the request sets was given its wait by the method that built it.
            let request = match route_limits::route_wait(endpoint, self.auto_activate) {
                Some(wait) => request.timeout(wait),
                None => request,
            };
            // built here so the wait a try was given can be said
            let (client, request) = request.build_split();
            let each = match &request {
                Ok(r) => r.timeout().copied(),
                // not sent: no wait was taken
                Err(_) => None,
            }
            .unwrap_or(REQUEST_TIMEOUT);
            let sent = match request {
                Ok(request) => client.execute(request).await,
                Err(e) => Err(e),
            };
            match sent {
                Ok(res) => {
                    self.answered.store(true, Ordering::Release);
                    response_headers::record_stages(endpoint, res.headers());
                    let said = response_headers::aim_checks(res.headers()).bits();
                    self.aim_checks.fetch_or(said, Ordering::Relaxed);
                    if let Some(state) = response_headers::sim_health(res.headers()) {
                        self.store_session_state(state);
                    }
                    // Record but don't classify yet — status-level handling
                    // happens in the json_* helpers so the "5xx but recovered
                    // via retry" case is still counted as success.
                    return Ok(res);
                }
                Err(e) => {
                    let retryable =
                        (e.is_connect() || e.is_request()) && send_again(replay, e.is_connect());
                    if !retryable || attempts_left == 0 {
                        let is_connect = e.is_connect();
                        let err_str = format!("{e}");
                        self.record_outcome(endpoint, false, &err_str);
                        if is_connect && let Some(died) = self.probe_death(endpoint, &err_str).await
                        {
                            return Err(died);
                        }
                        // the port took the connection and closed it, and
                        // nothing was ever read from it: a port held open
                        // with no runner behind it. A wait this side gave
                        // up on is not that: something may be working
                        if !is_connect && !e.is_timeout() && !self.has_answered() {
                            // an action is not sent twice, and the port did
                            // take it: the sentence keeps that
                            let under = if send_again(replay, is_connect) {
                                err_str
                            } else {
                                format!("{err_str}; the request was sent once and not sent again")
                            };
                            return Err(self.never_answered(endpoint, Some(&under)));
                        }
                        if !send_again(replay, is_connect) {
                            return Err(RunnerTransportError::SentWithoutAnswer {
                                endpoint: endpoint.to_string(),
                                source: e,
                            });
                        }
                        // a read the runner took and never answered, at
                        // every try made: no answer, and not an error it
                        // gave. A try that failed another way is that error
                        let source = match (e.is_timeout(), otherwise) {
                            (true, None) => {
                                return Err(RunnerTransportError::NoAnswerWithin {
                                    endpoint: endpoint.to_string(),
                                    tries: TRANSPORT_MAX_ATTEMPTS - attempts_left,
                                    each,
                                });
                            }
                            (true, Some(earlier)) => earlier,
                            (false, _) => e,
                        };
                        return Err(RunnerTransportError::FetchFailed {
                            endpoint: endpoint.to_string(),
                            source,
                        });
                    }
                    if !e.is_timeout() {
                        otherwise = Some(e);
                    }
                    tokio::time::sleep(Duration::from_millis(TRANSPORT_BACKOFF_MS)).await;
                }
            }
        }
    }

    pub(crate) fn record_outcome(&self, endpoint: &str, success: bool, err: &str) {
        let mut guard = self
            .liveness
            .lock()
            .expect("liveness mutex must not be poisoned");
        if let Some(state) = guard.as_mut() {
            state.record(endpoint, success, err);
        }
    }

    fn preflight_liveness(&self) -> Option<RunnerTransportError> {
        let guard = self
            .liveness
            .lock()
            .expect("liveness mutex must not be poisoned");
        if let Some(state) = guard.as_ref() {
            if state.died {
                return Some(RunnerTransportError::RunnerDied {
                    last_seen_ms: state.last_seen_ms,
                    last_error: state.last_error.clone(),
                });
            }
            return state.degraded();
        }
        None
    }

    async fn probe_death(&self, endpoint: &str, err_str: &str) -> Option<RunnerTransportError> {
        // Snapshot `last_seen_ms` before probing so the caller can
        // report "last successful contact at X".
        let last_seen_ms = {
            let guard = self
                .liveness
                .lock()
                .expect("liveness mutex must not be poisoned");
            guard.as_ref().map(|s| s.last_seen_ms).unwrap_or(0)
        };
        let url = format!("{}/health", self.base);
        let alive = tokio::time::timeout(Duration::from_millis(1000), self.client.get(&url).send())
            .await
            .ok()
            .and_then(|r| r.ok())
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        if alive {
            return None;
        }
        {
            let mut guard = self
                .liveness
                .lock()
                .expect("liveness mutex must not be poisoned");
            if let Some(state) = guard.as_mut() {
                state.died = true;
                state.last_endpoint = endpoint.to_string();
                state.last_error = err_str.to_string();
            }
        }
        // "Died mid-session" is only true of a runner that ever answered
        // this client, `/health` included. Where nothing did, the honest
        // story is "not reachable; is the runner up?", and telling a
        // first-time user their runner "died" sent them hunting for a
        // crash that never happened.
        if !self.has_answered() {
            return Some(self.never_answered(endpoint, Some(err_str)));
        }
        Some(RunnerTransportError::RunnerDied {
            last_seen_ms,
            last_error: err_str.to_string(),
        })
    }

    /// Ask the runner which spaces a tap is about to cross.
    ///
    /// `Ok(None)` means this runner has no such route. Every runner
    /// shipped before it does, and they drive apps fine — treating a
    /// missing route as a failure would break every working setup on
    /// the day the check arrived.
    pub async fn coordinate_space(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<Option<smix_runner_wire::CoordinateSpace>, RunnerTransportError> {
        let endpoint = "/coordinate-space";
        let url = self.url(endpoint, None);
        let res = self
            .send_with_retry(endpoint, Replay::Safe, |c| {
                self.apply_context(c.get(&url).query(&[("nx", nx), ("ny", ny)]))
            })
            .await?;
        let status = res.status();
        if status.as_u16() == 404 {
            // Not an error and not a verdict: this runner predates the
            // route. The caller has to be able to tell that apart from
            // both answers, because "nobody asked" and "the spaces
            // agree" look identical everywhere downstream.
            self.record_outcome(endpoint, true, "route absent");
            return Ok(None);
        }
        if !status.is_success() {
            let body = self.body_of(endpoint, res).await?;
            let err = RunnerTransportError::NonSuccessStatus {
                endpoint: endpoint.to_string(),
                status: status.as_u16(),
                body,
            };
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        match res.json::<smix_runner_wire::CoordinateSpace>().await {
            Ok(space) => {
                self.record_outcome(endpoint, true, "");
                Ok(Some(space))
            }
            Err(source) => {
                let err = RunnerTransportError::NonJsonBody {
                    endpoint: endpoint.to_string(),
                    source,
                };
                self.record_outcome(endpoint, false, &err.to_string());
                Err(err)
            }
        }
    }

    /// `GET /screenshot` — the whole screen as PNG bytes, taken inside the
    /// runner (`XCUIScreen` on iOS; the Android runner serves it too).
    pub async fn screenshot(&self) -> Result<Vec<u8>, RunnerTransportError> {
        let endpoint = "/screenshot";
        let url = self.url(endpoint, None);
        let res = self
            .send_with_retry(endpoint, Replay::Safe, |c| self.apply_context(c.get(&url)))
            .await?;
        let status = res.status();
        if !status.is_success() {
            // The 503 is deliberate on the runner's side: it means
            // XCUIScreen produced nothing, which is a different thing
            // from a screen that is blank. Carrying its words through is
            // what keeps those two apart upstream.
            let body = self.body_of(endpoint, res).await?;
            let err = RunnerTransportError::NonSuccessStatus {
                endpoint: endpoint.to_string(),
                status: status.as_u16(),
                body,
            };
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        // Bytes, not text: this route answers with a raw PNG rather than
        // JSON or base64, and any string round-trip would corrupt it.
        let bytes = match res.bytes().await {
            Ok(b) => b,
            Err(source) => {
                let err = RunnerTransportError::NonJsonBody {
                    endpoint: endpoint.to_string(),
                    source,
                };
                self.record_outcome(endpoint, false, &err.to_string());
                return Err(err);
            }
        };
        if bytes.is_empty() {
            // A zero-byte PNG is not a picture of nothing. Handing one
            // back makes every assertion downstream measure an empty
            // file, and none of them would say so.
            let err = RunnerTransportError::MalformedBody {
                endpoint: endpoint.to_string(),
                detail: "the runner answered 200 with no image bytes".to_string(),
            };
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        self.record_outcome(endpoint, true, "");
        Ok(bytes.to_vec())
    }

    pub(crate) async fn json_post<B: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        body: &B,
        include: Option<IncludeScope>,
    ) -> Result<T, RunnerTransportError> {
        self.json_post_within(endpoint, body, include, REQUEST_TIMEOUT)
            .await
    }

    /// [`Self::json_post`] for a request that may take longer than
    /// [`REQUEST_TIMEOUT`].
    pub(crate) async fn json_post_within<B: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        body: &B,
        include: Option<IncludeScope>,
        timeout: Duration,
    ) -> Result<T, RunnerTransportError> {
        let url = self.url(endpoint, include);
        let res = self
            .send_with_retry(endpoint, Replay::ActsOnDevice, |c| {
                self.apply_context(c.post(&url).json(body).timeout(timeout))
            })
            .await?;
        let status = res.status();
        if !status.is_success() {
            let body = self.body_of(endpoint, res).await?;
            let err = classify_error_body(endpoint, status.as_u16(), &body);
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        match res.json::<T>().await {
            Ok(v) => {
                self.record_outcome(endpoint, true, "");
                Ok(v)
            }
            Err(source) => {
                let err = RunnerTransportError::NonJsonBody {
                    endpoint: endpoint.to_string(),
                    source,
                };
                self.record_outcome(endpoint, false, &err.to_string());
                Err(err)
            }
        }
    }

    // ---- public methods (mirrors TS RunnerClient surface) ----

    /// `GET /display` — the screen's size in pixels and how many of those
    /// pixels make one device-independent point. Android only: the iOS
    /// runner's tree is in points already, so there is nothing to ask.
    pub async fn display(&self) -> Result<DisplayInfo, RunnerTransportError> {
        self.json_get("/display", None).await
    }

    /// `GET /health` — bare alive probe (no memoization). Returns true on 2xx.
    pub async fn health(&self) -> bool {
        let url = self.url("/health", None);
        let ok = match self.client.get(&url).send().await {
            Ok(res) => res.status().is_success(),
            Err(_) => false,
        };
        if let Some(monitor) = &self.sim_health {
            if ok {
                monitor.record_health_ok();
            } else {
                monitor.record_health_fail();
            }
        }
        ok
    }

    /// `GET /health` extended — parses the JSON body carrying uptime /
    /// activation counters / open-session count. Legacy runners return a
    /// bare 200 with no body; for those this returns a default
    /// [`smix_runner_wire::HealthResponse`] with only `ok = true` set.
    pub async fn health_detail(
        &self,
    ) -> Result<smix_runner_wire::HealthResponse, RunnerTransportError> {
        let url = self.url("/health", None);
        let res = self.client.get(&url).send().await.map_err(|source| {
            if let Some(monitor) = &self.sim_health {
                monitor.record_health_fail();
            }
            RunnerTransportError::FetchFailed {
                endpoint: "/health".into(),
                source,
            }
        })?;
        let status = res.status();
        if !status.is_success() {
            if let Some(monitor) = &self.sim_health {
                monitor.record_health_fail();
            }
            let body = self.body_of("/health", res).await?;
            return Err(RunnerTransportError::NonSuccessStatus {
                endpoint: "/health".into(),
                status: status.as_u16(),
                body,
            });
        }
        if let Some(monitor) = &self.sim_health {
            monitor.record_health_ok();
        }
        // Legacy runners return an empty body; treat parse
        // failure as {ok: true} to keep the "health passed" invariant.
        let text = self.body_of("/health", res).await?;
        if text.trim().is_empty() {
            return Ok(smix_runner_wire::HealthResponse {
                ok: true,
                ..Default::default()
            });
        }
        Ok(
            serde_json::from_str(&text).unwrap_or(smix_runner_wire::HealthResponse {
                ok: true,
                ..Default::default()
            }),
        )
    }
}

#[cfg(test)]
mod tests;

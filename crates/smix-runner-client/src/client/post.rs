use crate::*;

/// What one request asks for beyond the client's own state.
#[derive(Clone, Copy, Default)]
pub(crate) struct PerRequest {
    /// Keep the runner's reply out of the liveness history.
    pub(crate) secret: bool,
    /// Send `Input-Dispatch-Mode: key-events`, whatever mode the client has.
    pub(crate) key_events: bool,
}

impl HttpRunnerClient {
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
        self.json_post_within_recorded(endpoint, body, include, timeout, PerRequest::default())
            .await
    }

    /// Keep a declared secret's runner reply out of the liveness history.
    /// The typed caller still gets the original error to read and redact.
    pub(crate) async fn json_post_within_recorded<B: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        body: &B,
        include: Option<IncludeScope>,
        timeout: Duration,
        per: PerRequest,
    ) -> Result<T, RunnerTransportError> {
        let url = self.url(endpoint, include);
        let mode = if per.key_events {
            Some(InputDispatchMode::KeyEvents)
        } else {
            self.input_dispatch_mode
        };
        let res = self
            .send_with_retry(endpoint, Replay::ActsOnDevice, |c| {
                self.apply_context_in(mode, c.post(&url).json(body).timeout(timeout))
            })
            .await?;
        let status = res.status();
        if !status.is_success() {
            // the status says the act was refused, whatever became of the
            // rest; the words keep it from reading as a missing route
            let body = match res.text().await {
                Ok(body) => body,
                Err(cut) => format!("the answer was cut short: {cut}"),
            };
            let err = classify_error_body(endpoint, status.as_u16(), &body);
            let recorded = if per.secret {
                format!(
                    "HTTP {}: {}",
                    status.as_u16(),
                    crate::typed_answer::LEFT_OUT
                )
            } else {
                err.to_string()
            };
            self.record_outcome(endpoint, false, &recorded);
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
}

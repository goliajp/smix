//! `GET` requests whose answer is JSON.

use serde::Deserialize;

use crate::{HttpRunnerClient, IncludeScope, Replay, RunnerTransportError, classify_error_body};

impl HttpRunnerClient {
    /// The body of `res`. A read that fails is a failed fetch: taken for
    /// an empty body, a `404 {"error":"not_found"}` cut on the way would
    /// read as the bare 404 of a runner without the route.
    pub(crate) async fn body_of(
        &self,
        endpoint: &str,
        res: reqwest::Response,
    ) -> Result<String, RunnerTransportError> {
        match res.text().await {
            Ok(body) => Ok(body),
            Err(source) => {
                let err = RunnerTransportError::FetchFailed {
                    endpoint: endpoint.to_string(),
                    source,
                };
                self.record_outcome(endpoint, false, &err.to_string());
                Err(err)
            }
        }
    }

    pub(crate) async fn json_get<T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        include: Option<IncludeScope>,
    ) -> Result<T, RunnerTransportError> {
        Ok(self.json_get_headed(endpoint, include).await?.0)
    }

    /// [`Self::json_get`], with the response's headers: for an answer the
    /// runner gives partly in a header.
    pub(crate) async fn json_get_headed<T: for<'de> Deserialize<'de>>(
        &self,
        endpoint: &str,
        include: Option<IncludeScope>,
    ) -> Result<(T, reqwest::header::HeaderMap), RunnerTransportError> {
        let url = self.url(endpoint, include);
        let res = self
            .send_with_retry(endpoint, Replay::Safe, |c| self.apply_context(c.get(&url)))
            .await?;
        let status = res.status();
        if !status.is_success() {
            let body = self.body_of(endpoint, res).await?;
            let err = classify_error_body(endpoint, status.as_u16(), &body);
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        let headers = res.headers().clone();
        match res.json::<T>().await {
            Ok(v) => {
                self.record_outcome(endpoint, true, "");
                Ok((v, headers))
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

//! Why a request that went out came back with nothing.
//!
//! reqwest prints every one of these as "error sending request for url",
//! which is the same sentence for the host giving up on a slow runner and
//! for the runner hanging up mid-request. The two send a reader in
//! different directions — a busy device, or a runner that went away — so
//! the answer names which, and carries the causes underneath.

use std::error::Error as _;

/// How a request to a runner that has never answered begins its message.
/// Exported so a caller that knows the device can say how to start one.
pub const NEVER_ANSWERED: &str = "SmixRunner never answered at";

/// What a command says when this machine records a runner for the device
/// on `port`, the runner did not answer, and the command finished without
/// it: `what` is the part of its result that was not read. One sentence
/// form for every such command.
pub fn recorded_and_unanswered(port: u16, what: &str) -> String {
    format!("the runner recorded on port {port} did not answer, so {what} was not read")
}

impl crate::HttpRunnerClient {
    /// `GET /health` memoized: the first call probes, and after one
    /// success the rest are no-ops.
    ///
    /// # Errors
    ///
    /// [`crate::RunnerTransportError::Unreachable`], beginning with
    /// [`NEVER_ANSWERED`], when nothing answered. A runner that answered
    /// with another status answered: that is
    /// [`crate::RunnerTransportError::NonSuccessStatus`] with the status
    /// and the body, the body kept as every route's error body is.
    pub async fn ensure_reachable(&self) -> Result<(), crate::RunnerTransportError> {
        use std::sync::atomic::Ordering;
        if self.reachable.load(Ordering::Acquire) {
            return Ok(());
        }
        let answered = self.client.get(self.url("/health", None)).send().await;
        let ok = matches!(&answered, Ok(res) if res.status().is_success());
        if answered.is_ok() {
            self.answered.store(true, Ordering::Release);
        }
        if let Some(monitor) = &self.sim_health {
            if ok {
                monitor.record_health_ok();
            } else {
                monitor.record_health_fail();
            }
        }
        match answered {
            Ok(_) if ok => {
                self.reachable.store(true, Ordering::Release);
                Ok(())
            }
            Ok(res) => {
                let status = res.status().as_u16();
                let body = self.body_of("/health", res).await?;
                Err(crate::classify_error_body("/health", status, &body))
            }
            Err(_) => Err(self.never_answered("/health", None)),
        }
    }

    /// The error of a request to `endpoint` on a port nothing has ever
    /// answered on; `under` is the error the request itself ended with.
    pub(crate) fn never_answered(
        &self,
        endpoint: &str,
        under: Option<&str>,
    ) -> crate::RunnerTransportError {
        let under = under.map(|e| format!(" ({e})")).unwrap_or_default();
        crate::RunnerTransportError::Unreachable {
            endpoint: endpoint.to_string(),
            message: format!(
                "{NEVER_ANSWERED} {} — start it with `smix runner up`{under}",
                self.base
            ),
        }
    }

    /// Whether any answer was ever read on this client. A request that
    /// gets none after that is of a runner that was there.
    pub(crate) fn has_answered(&self) -> bool {
        self.answered.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl crate::RunnerTransportError {
    /// For a request that went out unanswered: `Some(true)` when the host
    /// stopped waiting, `Some(false)` when the connection closed first.
    /// `None` for every other failure.
    pub fn unanswered_because_the_host_stopped_waiting(&self) -> Option<bool> {
        match self {
            Self::SentWithoutAnswer { source, .. } => Some(source.is_timeout()),
            _ => None,
        }
    }
}

impl crate::RunnerTransportError {
    /// Whether the runner reset the connection under this error
    /// (`ECONNRESET`, read from the error's kind, not its words). A runner
    /// that resets a connection had taken it: something was there, and
    /// what was sent may have arrived.
    pub fn the_runner_reset_the_connection(&self) -> bool {
        match self {
            Self::FetchFailed { source, .. } | Self::SentWithoutAnswer { source, .. } => {
                reset_under(source)
            }
            Self::OutlastsTheRunner { .. }
            | Self::NonSuccessStatus { .. }
            | Self::NonJsonBody { .. }
            | Self::MalformedBody { .. }
            | Self::Unreachable { .. }
            | Self::Preflight { .. }
            | Self::Refused { .. }
            | Self::AppUnavailable { .. }
            | Self::RunnerDegraded { .. }
            | Self::RunnerDied { .. }
            | Self::RefusedNaming { .. } => false,
        }
    }
}

/// Whether an `io::Error` of kind `ConnectionReset` is among `e`'s causes.
fn reset_under(e: &reqwest::Error) -> bool {
    let mut next = e.source();
    while let Some(cause) = next {
        if cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::ConnectionReset)
        {
            return true;
        }
        next = cause.source();
    }
    false
}

/// The reason, in words, for a request that was sent and not answered.
pub(crate) fn why(e: &reqwest::Error) -> String {
    let causes = causes(e);
    if e.is_timeout() {
        format!("the host stopped waiting before the runner answered ({causes})")
    } else {
        format!("the connection closed before an answer came ({causes})")
    }
}

/// Every cause under `e`, outermost first, joined — reqwest's own line
/// stops at the first.
pub(crate) fn causes(e: &reqwest::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut next = e.source();
    while let Some(cause) = next {
        let text = cause.to_string();
        if parts.last() != Some(&text) {
            parts.push(text);
        }
        next = cause.source();
    }
    parts.join(": ")
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::TcpListener;
    use std::time::Duration;

    use super::*;

    /// A loopback server that reads the request, then does `then`.
    fn server(then: fn(std::net::TcpStream)) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut chunk = [0u8; 4096];
                let _ = s.read(&mut chunk);
                then(s);
            }
        });
        port
    }

    async fn post(port: u16, timeout: Duration) -> reqwest::Error {
        reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .timeout(timeout)
            .build()
            .expect("client")
            .post(format!("http://127.0.0.1:{port}/hide-keyboard"))
            .body("{}")
            .send()
            .await
            .expect_err("nothing answered")
    }

    #[tokio::test]
    async fn a_runner_too_slow_to_answer_is_named_as_the_host_giving_up() {
        let port = server(|s| {
            std::thread::sleep(Duration::from_secs(3));
            drop(s);
        });
        let e = post(port, Duration::from_millis(300)).await;
        let said = why(&e);
        assert!(said.starts_with("the host stopped waiting"), "{said}");
    }

    #[tokio::test]
    async fn a_runner_that_hangs_up_is_named_as_the_connection_closing() {
        let port = server(drop);
        let e = post(port, Duration::from_secs(10)).await;
        let said = why(&e);
        assert!(said.starts_with("the connection closed"), "{said}");
        // the cause under reqwest's own sentence is carried, not dropped
        assert!(said.matches(": ").count() >= 1, "{said}");
    }
}

use crate::*;

// -------------------- Error types ----------------------------------------

/// Transport-level failure (network, non-2xx, malformed body). Mirrors
/// TS `RunnerTransportError` 1:1.
/// `#[non_exhaustive]` because this list grows whenever a route learns to
/// say something more precise than "no", and every such addition would
/// otherwise cost a major on its own. Unlike a new verb — which an
/// external executor must handle or silently skip — a transport error a
/// caller has not heard of degrades into its `_` arm, which is the same
/// place it would have landed before. The charge is paid once here.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RunnerTransportError {
    #[error("runner {endpoint} fetch failed: {}", crate::unanswered::causes(.source))]
    FetchFailed {
        endpoint: String,
        #[source]
        source: reqwest::Error,
    },
    /// The request went out and no answer came back — a timeout, or the
    /// connection closing after the request was written. The runner may
    /// have carried it out, so it was not sent again: a second tap or a
    /// second round of typing is not the same as one.
    #[error(
        "runner {endpoint}: the request was sent and no answer came back — {}. \
         It may have acted on the device, so it was not sent again",
        crate::unanswered::why(.source)
    )]
    SentWithoutAnswer {
        endpoint: String,
        #[source]
        source: reqwest::Error,
    },
    /// Not sent: the host would wait `wait` for it, and the iOS runner's
    /// server lets a handler run only `limit` before answering 500 in its
    /// place. Refused here so the reason names the length, not a 500.
    #[error(
        "runner {endpoint}: not sent — the host would wait {} s for it and the runner lets \
         one request run at most {} s. Split it into shorter steps",
        .wait.as_secs(),
        .limit.as_secs()
    )]
    OutlastsTheRunner {
        endpoint: String,
        wait: Duration,
        limit: Duration,
    },
    /// A request that reads went out and the host stopped waiting with no
    /// answer: `tries` times, each after `each`. The runner took the
    /// connection and never answered, which is neither an answer nor an
    /// error it gave.
    #[error("the runner {}", crate::unanswered::within(.endpoint, *.tries, *.each))]
    NoAnswerWithin {
        endpoint: String,
        tries: u32,
        each: Duration,
    },
    #[error("runner {endpoint} returned status {status}: {body}")]
    NonSuccessStatus {
        endpoint: String,
        status: u16,
        body: String,
    },
    #[error("runner {endpoint} returned non-JSON body: {source}")]
    NonJsonBody {
        endpoint: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("runner {endpoint} returned malformed body: {detail}")]
    MalformedBody { endpoint: String, detail: String },
    #[error("runner {endpoint} unreachable: {message}")]
    Unreachable { endpoint: String, message: String },
    /// The injected preflight check refused the request before dispatch.
    #[error("refusing to drive this port: {source}")]
    Preflight {
        #[source]
        source: Arc<dyn std::error::Error + Send + Sync>,
    },
    /// The runner answered HTTP 200 with `{"ok":false}` — the handler
    /// ran and reports the action failed (element synthesis failed,
    /// unknown orientation, in-handler exception fallback, …). Eleven
    /// act routes used to discard the body as `serde_json::Value`, so
    /// this signal was invisible: a tap whose terminal synthesis failed
    /// reported success all the way up.
    #[error("runner {endpoint} answered ok:false — {}", saw.as_deref().unwrap_or("the action did not happen"))]
    Refused {
        endpoint: String,
        /// What the route read while refusing, when it says: the
        /// orientation an iOS turn read back. `None` for a bare `ok:false`.
        saw: Option<String>,
    },
    /// The runner returned
    /// `{"ok":false,"error":"snapshot_unavailable"}` (or the enriched
    /// body with `target`/`reason` fields). This is not a network
    /// failure — it means XCUITest could not snapshot the app the client
    /// asked about. Callers that see this after all retries can surface
    /// an AI-readable hint about foreground state.
    #[error(
        "runner {endpoint}: app unavailable (target={target:?}, reason={reason:?}, category={category:?}, hint={hint:?})"
    )]
    AppUnavailable {
        endpoint: String,
        target: Option<String>,
        /// Legacy free-form `reason` string, kept for wire
        /// compatibility with runners that predate `category`.
        reason: Option<String>,
        /// Categorized enum from the runner's tree-unavailable
        /// envelope. `None` when the runner is too old to emit it;
        /// string values are the kebab-case identifiers in
        /// `AppUnavailableReason`: `crashed-during-init`,
        /// `alive-but-tree-empty`, `alive-but-tree-stale`,
        /// `driver-disconnected`, `not-running`, `unknown`.
        category: Option<String>,
        /// Actionable text steering downstream tooling. `None` when
        /// the runner is too old to emit it.
        hint: Option<String>,
    },
    /// Client-side rolling-window observation: consecutive requests
    /// have been failing (5xx, unreachable, non-JSON). The runner is
    /// still responding to the transport, but its answers are unsound
    /// — surfacing this instead of silently returning stale bodies is
    /// the whole point of [`HttpRunnerClient::with_liveness_window`].
    #[error(
        "runner degraded: {non_success_recent}/{window} recent requests failed \
         (last_endpoint={last_endpoint}, last_error={last_error})"
    )]
    RunnerDegraded {
        window: usize,
        non_success_recent: usize,
        last_endpoint: String,
        last_error: String,
    },
    /// Client-side observation of a hard runner death. Triggered when a
    /// `is_connect()` error fires AND a `/health` probe times out or
    /// returns a non-2xx within 1 s. Distinct from
    /// [`RunnerTransportError::Unreachable`] which fires on the initial
    /// reachability probe; `RunnerDied` fires mid-session after
    /// `ensure_reachable` had already succeeded.
    #[error("runner died mid-session: last_seen_ms={last_seen_ms}, last_error={last_error}")]
    RunnerDied {
        last_seen_ms: u64,
        last_error: String,
    },
    /// The runner refused AND said which refusal it was.
    ///
    /// `ok:false` alone is one sentence for several situations. A consumer
    /// met it from `/hide-keyboard` with the keyboard unmistakably on
    /// screen and could not tell it from the answer for no keyboard at
    /// all — nor from XCUITest raising while it looked. Those want
    /// opposite responses, so the route names its case and this carries
    /// the name through instead of flattening it back to a bool.
    #[error("runner {endpoint} refused: {kind} — {saw}")]
    RefusedNaming {
        endpoint: String,
        /// The runner's own word for this refusal, e.g.
        /// `keyboard_did_not_close` / `keyboard_state_unknown`.
        kind: String,
        /// What it observed while refusing. The half a reader acts on.
        saw: String,
    },
}

impl RunnerTransportError {
    /// A bare `ok:false` from `endpoint`, with nothing read.
    pub fn refused(endpoint: &str) -> Self {
        Self::Refused {
            endpoint: endpoint.to_string(),
            saw: None,
        }
    }

    /// The variant's name. The match is exhaustive here, where the enum is
    /// defined, so a test outside this crate that holds a table of one error
    /// per variant can tell which variant each entry is. Not part of the
    /// supported surface.
    #[doc(hidden)]
    pub fn variant(&self) -> &'static str {
        match self {
            Self::FetchFailed { .. } => "FetchFailed",
            Self::SentWithoutAnswer { .. } => "SentWithoutAnswer",
            Self::OutlastsTheRunner { .. } => "OutlastsTheRunner",
            Self::NoAnswerWithin { .. } => "NoAnswerWithin",
            Self::NonSuccessStatus { .. } => "NonSuccessStatus",
            Self::NonJsonBody { .. } => "NonJsonBody",
            Self::MalformedBody { .. } => "MalformedBody",
            Self::Unreachable { .. } => "Unreachable",
            Self::Preflight { .. } => "Preflight",
            Self::Refused { .. } => "Refused",
            Self::AppUnavailable { .. } => "AppUnavailable",
            Self::RunnerDegraded { .. } => "RunnerDegraded",
            Self::RunnerDied { .. } => "RunnerDied",
            Self::RefusedNaming { .. } => "RefusedNaming",
        }
    }
}

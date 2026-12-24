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
    format!("the runner recorded on port {port} could not be reached, so {what} was not read")
}

/// One reason a runner takes a read and does not answer, and what to look
/// at next: said after the sentence of [`RunnerTransportError::did_not_answer`]
/// and as the hint of a failure built from that error.
///
/// [`RunnerTransportError::did_not_answer`]: crate::RunnerTransportError::did_not_answer
pub const NO_ANSWER_NEXT: &str = "the runner may be waiting on the app under test, for \
    example on a main thread kept busy; look at the screen (`smix sim screenshot --device \
    <device> <out.png>`) and at the app's own log before reading again";

/// `took the <endpoint> request and did not answer within <N> s (<k> tries
/// of <m> s)`: the whole wait is the tries times each one's wait, the pause
/// between tries aside.
pub(crate) fn within(endpoint: &str, tries: u32, each: std::time::Duration) -> String {
    let secs = |d: std::time::Duration| d.as_secs_f64();
    let word = if tries == 1 { "try" } else { "tries" };
    format!(
        "took the {endpoint} request and did not answer within {} s ({tries} {word} of {} s)",
        secs(each * tries),
        secs(each)
    )
}

impl crate::RunnerTransportError {
    /// For a request the runner took and never answered, after every try
    /// a read is allowed: `took the <endpoint> request and did not answer
    /// within <N> s (<k> tries of <m> s)`, said after `the runner`. `None`
    /// for every other failure, an error answer included.
    pub fn did_not_answer(&self) -> Option<String> {
        let Self::NoAnswerWithin {
            endpoint,
            tries,
            each,
        } = self
        else {
            return None;
        };
        Some(within(endpoint, *tries, *each))
    }

    /// `said`, followed by [`NO_ANSWER_NEXT`] when this is a read the
    /// runner took and never answered; `said` alone otherwise.
    pub fn and_what_next(&self, said: impl Into<String>) -> String {
        let said = said.into();
        match self.did_not_answer() {
            Some(_) => format!("{said}; {NO_ANSWER_NEXT}"),
            None => said,
        }
    }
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
        self.may_reach()?;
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
                "{NEVER_ANSWERED} {} — start it with {}{under}",
                self.base,
                smix_runner_wire::bring_up::RUNNER_UP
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
            | Self::NoAnswerWithin { .. }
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

    /// A read the runner takes and never answers is sent every try there
    /// is, each waited for in full, and the error says so without saying
    /// the runner answered.
    #[tokio::test]
    async fn a_read_never_answered_is_tried_every_time_and_said_as_no_answer() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let taken = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&taken);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                counted.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut chunk = [0u8; 4096];
                    let _ = s.read(&mut chunk);
                    std::thread::sleep(Duration::from_secs(5));
                });
            }
        });
        let each = Duration::from_millis(200);
        let client = crate::HttpRunnerClient::new(port);
        // a route whose wait its request sets: the try takes the one the
        // request is built with
        let url = format!("http://127.0.0.1:{port}/tap-at-norm-coord");
        let e = client
            .send_with_retry("/tap-at-norm-coord", crate::Replay::Safe, |c| {
                c.get(&url).timeout(each)
            })
            .await
            .expect_err("nothing answered");
        assert_eq!(taken.load(Ordering::SeqCst), 3);
        assert_eq!(e.variant(), "NoAnswerWithin");
        assert_eq!(
            e.did_not_answer().as_deref(),
            Some(
                "took the /tap-at-norm-coord request and did not answer within 0.6 s (3 tries of \
                 0.2 s)"
            )
        );
        assert_eq!(
            e.to_string(),
            "the runner took the /tap-at-norm-coord request and did not answer within 0.6 s (3 \
             tries of 0.2 s)"
        );
    }

    /// A read whose first try the runner reset and whose later tries it
    /// never answered is not one never answered at every try: it is not said
    /// as no answer.
    #[tokio::test]
    async fn a_read_reset_once_then_never_answered_is_not_said_as_no_answer() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let taken = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&taken);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let n = counted.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    if n == 0 {
                        // closed with the request unread: the kernel resets
                        std::thread::sleep(Duration::from_millis(100));
                        drop(s);
                        return;
                    }
                    let mut chunk = [0u8; 4096];
                    let _ = s.read(&mut chunk);
                    std::thread::sleep(Duration::from_secs(5));
                });
            }
        });
        let client = crate::HttpRunnerClient::new(port);
        let url = format!("http://127.0.0.1:{port}/tap-at-norm-coord");
        let e = client
            .send_with_retry("/tap-at-norm-coord", crate::Replay::Safe, |c| {
                c.get(&url).timeout(Duration::from_millis(300))
            })
            .await
            .expect_err("nothing answered");
        assert_eq!(taken.load(Ordering::SeqCst), 3, "{e}");
        assert_eq!(e.variant(), "FetchFailed", "{e}");
        // the error is the reset try's, not the last try's wait
        assert!(e.the_runner_reset_the_connection(), "{e}");
        assert_eq!(e.did_not_answer(), None, "{e}");
    }

    /// The guide states the keyboard read's longest wait; it is the one the
    /// client works out.
    #[test]
    fn the_guide_states_the_keyboard_read_s_longest_wait() {
        let each = crate::route_limits::route_wait("/keyboard-state", false).expect("a fixed wait");
        let said = within("/keyboard-state", crate::TRANSPORT_MAX_ATTEMPTS, each);
        let guide = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ai-guide/05-cli.md"),
        )
        .expect("the guide");
        let guide = guide.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            guide.contains(&format!("`why` then says `{said}`")),
            "{said}"
        );
        let tries = crate::TRANSPORT_MAX_ATTEMPTS;
        assert!(
            guide.contains(&format!("a read is sent up to {tries} times")),
            "{tries}"
        );
        let one = format!(
            "`GET /keyboard-state`, {} s for each try",
            each.as_secs_f64()
        );
        assert!(guide.contains(&one), "{one}");
        let twice = format!("about {} s", (each * tries * 2).as_secs_f64());
        assert!(guide.contains(&twice), "{twice}");
    }

    /// A page of the repository, its whitespace folded to single spaces.
    fn page(path: &str) -> String {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path);
        let text = std::fs::read_to_string(&at).expect("the page");
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The pages that say what `cause: host` means for a runner's
    /// transport error name a read never answered: the error page with the
    /// sentence's start and the next command as the hint gives it, the
    /// migration page with the variant and its old and new cause.
    #[test]
    fn the_error_and_migration_pages_name_a_read_never_answered() {
        let silent = crate::RunnerTransportError::NoAnswerWithin {
            endpoint: "<route>".into(),
            tries: 1,
            each: Duration::from_secs(1),
        };
        let said = silent.to_string();
        let start = &said[..said.find(" within").expect("a wait")];
        let next = NO_ANSWER_NEXT.split('`').nth(1).expect("a quoted command");
        let errors = page("docs/ai-guide/07-errors.md");
        assert!(errors.contains(&format!("`{start} within")), "{start}");
        assert!(errors.contains(&format!("`{next}`")), "{next}");
        let migrating = page("docs/migrating-to-27.md");
        let variant = format!("new `{}`", silent.variant());
        assert!(migrating.contains(&variant), "{variant}");
        let moved = "were `cause: smix` and are now `cause: host`";
        assert!(migrating.contains(moved), "{moved}");
    }

    /// The changelog's `/keyboard-state` item names each surface the iOS
    /// key press reads that route through, the MCP tool and the SDK's
    /// methods included.
    #[test]
    fn the_changelog_names_every_key_press_that_reads_the_keyboard_state() {
        let changelog = page("CHANGELOG.md");
        let item_end = changelog
            .find("on iOS (`/keyboard-state`)")
            .expect("the /keyboard-state item");
        let item_start = changelog[..item_end].rfind("- `").expect("its start");
        let item = &changelog[item_start..item_end];
        let surfaces = [
            "`press-key`",
            "`pressKey`",
            "`smix_press_key`",
            "`App::press_key`",
            "`App::press_key_saying`",
            "bindings",
        ];
        for surface in surfaces {
            assert!(item.contains(surface), "{surface} in {item}");
        }
        assert_eq!(surfaces.len(), 6);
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

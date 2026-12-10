//! Driving a runner, for the Swift and Kotlin SDKs.
//!
//! The shared driver owns the runner connection, session and coordinate settle.
//!
//! This is exported by proc-macro, not declared in `smix.udl`, and that is
//! not a preference. UDL scaffolding never wraps a future in a tokio
//! `Compat` — `async_runtime` does not appear anywhere in `uniffi_bindgen` —
//! while `#[uniffi::export(async_runtime = "tokio")]` does. The client is
//! reqwest, so a UDL-declared async fn here would be polled with no reactor
//! and panic at runtime, with nothing to catch it at compile time.

use std::sync::Arc;

use smix_driver::binding::{BindingDriver, BindingFailure, BindingSession};
use smix_driver::tv_swipe::swipe_refusal_for;
use smix_input::tv_swipe::SwipeEntry;
use smix_input::{KeyName, SwipeDirection};
use tokio_util::sync::CancellationToken;

/// Whose spelling a refusal is written in. The Kotlin SDK loads this
/// library on Android only; every other build is the Swift SDK's.
const CALLER: SwipeEntry = if cfg!(target_os = "android") {
    SwipeEntry::Kotlin
} else {
    SwipeEntry::Swift
};

/// What can go wrong driving the runner.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum DriveError {
    /// The runner could not be reached, or answered with a failure.
    ///
    /// The field is `detail`, not `message`: uniffi's Kotlin bindings make an
    /// error variant's fields into properties, and a `message` property
    /// collides with `Throwable.message` — the generated Kotlin does not
    /// compile.
    #[error("{detail}")]
    Transport {
        /// What the transport reported, verbatim.
        detail: String,
        /// The failure code the CLI gives the same error (`DRIVER_ERROR`,
        /// `ELEMENT_NOT_FOUND`, …); `None` for a value refused before any
        /// request.
        code: Option<String>,
        /// Whose failure it is: `smix`, `app`, `server`, `host`, `device`,
        /// `flow` or `unknown`: the CLI's `cause`, under another name
        /// because Kotlin's `Throwable.cause` takes that one.
        whose: String,
        /// What to do next, when the error says.
        hint: Option<String>,
    },
    /// The caller cancelled the call before the runner answered.
    #[error("cancelled")]
    Cancelled,
}

impl From<BindingFailure> for DriveError {
    fn from(failure: BindingFailure) -> Self {
        DriveError::Transport {
            detail: failure.message,
            code: Some(failure.code.as_str().to_string()),
            whose: failure.cause.as_str().to_string(),
            hint: failure.hint,
        }
    }
}

/// A value the caller passed that is refused before any request.
fn refused(detail: String) -> DriveError {
    DriveError::Transport {
        detail,
        code: None,
        whose: "flow".to_string(),
        hint: None,
    }
}

/// A runner's answer this side could not write out again as JSON.
fn unencoded(detail: String) -> DriveError {
    DriveError::Transport {
        detail,
        code: None,
        whose: "smix".to_string(),
        hint: None,
    }
}

/// Cancels a call that is still in flight.
///
/// Explicit, because a foreign `Task.cancel()` does not reach Rust: uniffi
/// 0.32.2 generates `rust_future_cancel` and neither the Swift nor the Kotlin
/// backend ever calls it, and Swift's async bridge suspends on
/// `withUnsafeContinuation` with no cancellation handler. Exporting a method
/// that looks cancellable through the language's own idiom and is not would
/// be a surface claiming something it does not do — the exact defect this
/// crate's neighbours are here to undo.
#[derive(uniffi::Object)]
pub struct CancelToken {
    inner: CancellationToken,
}

#[uniffi::export]
impl CancelToken {
    /// Cancel whatever call was given this token. Idempotent.
    pub fn cancel(&self) {
        self.inner.cancel();
    }

    /// Whether `cancel` has been called.
    pub fn is_cancelled(&self) -> bool {
        self.inner.is_cancelled()
    }
}

/// A runner, over HTTP on localhost.
#[derive(uniffi::Object)]
pub struct SmixDriver {
    client: BindingDriver,
}

/// Run `fut`, giving up if `token` is cancelled first.
async fn until_cancelled<T, E>(
    token: Option<Arc<CancelToken>>,
    fut: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, DriveError>
where
    DriveError: From<E>,
{
    match token {
        None => fut.await.map_err(DriveError::from),
        Some(token) => {
            tokio::select! {
                // Cancellation wins a tie: a caller who has said stop is not
                // interested in an answer that arrived at the same moment.
                biased;
                () = token.inner.cancelled() => Err(DriveError::Cancelled),
                result = fut => result.map_err(DriveError::from),
            }
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl SmixDriver {
    /// Point at a runner on `port` of this machine.
    #[uniffi::constructor]
    #[must_use]
    pub fn new(port: u16) -> Arc<Self> {
        Arc::new(SmixDriver {
            client: BindingDriver::new(port),
        })
    }

    /// A fresh token, for one call.
    #[must_use]
    pub fn cancel_token(&self) -> Arc<CancelToken> {
        Arc::new(CancelToken {
            inner: CancellationToken::new(),
        })
    }

    /// The accessibility tree, as JSON.
    ///
    /// JSON rather than a typed tree: `A11yNode` is recursive, and the
    /// selector core on this same boundary already takes the tree as JSON.
    pub async fn tree(&self, cancel: Option<Arc<CancelToken>>) -> Result<String, DriveError> {
        let client = &self.client;
        let tree =
            until_cancelled(cancel, async { client.told(client.tree().await).await }).await?;
        serde_json::to_string(&tree)
            .map_err(|e| unencoded(format!("could not encode the tree: {e}")))
    }

    /// Open a session bound to `bundle_id`.
    ///
    /// Everything that acts on an app goes through one, because the runner's
    /// session routes require the id — it names the cached application
    /// binding they act on.
    pub async fn open_session(
        &self,
        bundle_id: String,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<Arc<SmixSession>, DriveError> {
        let client = &self.client;
        let session = until_cancelled(cancel, async {
            client.told(client.open_session(bundle_id).await).await
        })
        .await?;
        Ok(Arc::new(SmixSession { session }))
    }

    /// The sessions the runner currently holds open, as JSON. For a caller
    /// reconciling its own handles with the runner's view.
    pub async fn list_sessions(
        &self,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<String, DriveError> {
        let client = &self.client;
        let sessions = until_cancelled(cancel, async {
            client.told(client.list_sessions().await).await
        })
        .await?;
        serde_json::to_string(&sessions)
            .map_err(|e| unencoded(format!("could not encode the sessions: {e}")))
    }
}

/// An open session. Holds the id the runner's app routes require, so there
/// is no way to ask for one of them without it.
#[derive(uniffi::Object)]
pub struct SmixSession {
    session: BindingSession,
}

impl SmixSession {
    /// `sent`, or the failure its error is, ended early by `cancel`.
    async fn told<T: Send>(
        &self,
        cancel: Option<Arc<CancelToken>>,
        sent: impl std::future::Future<Output = Result<T, smix_driver::binding::RunnerTransportError>>,
    ) -> Result<T, DriveError> {
        let driver = self.session.driver();
        until_cancelled(cancel, async { driver.told(sent.await).await }).await
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl SmixSession {
    /// The runner's token for this session.
    #[must_use]
    pub fn id(&self) -> String {
        self.session.id().to_owned()
    }

    /// Launch the session's app.
    pub async fn launch_app(&self, cancel: Option<Arc<CancelToken>>) -> Result<(), DriveError> {
        self.told(cancel, self.session.launch()).await
    }

    /// Terminate the session's app.
    pub async fn terminate_app(&self, cancel: Option<Arc<CancelToken>>) -> Result<(), DriveError> {
        self.told(cancel, self.session.terminate()).await
    }

    /// Tap the element with this accessibility id. Returns whether the
    /// runner found one to tap.
    ///
    /// This is how the SDKs tap: they resolve a selector to an id and pass
    /// it here, so no coordinate crosses the boundary. There is deliberately
    /// no absolute-pixel tap — the runner does not take one.
    pub async fn tap_by_id(
        &self,
        id: String,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<bool, DriveError> {
        self.told(cancel, self.session.driver().tap_by_id(&id))
            .await
    }

    /// Tap at a normalized coordinate, both in `0.0..=1.0`. The escape
    /// hatch, for targets with no accessibility semantics to select on.
    pub async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), DriveError> {
        until_cancelled(cancel, async {
            self.session
                .driver()
                .tap_at_norm_coord(nx, ny)
                .await
                .map(|_| ())
                .map_err(BindingFailure::from)
        })
        .await
    }

    /// Type into the focused element.
    pub async fn input_text(
        &self,
        text: String,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), DriveError> {
        self.told(cancel, self.session.driver().input_text(&text))
            .await
    }

    /// Press a key by name, read as a flow's `pressKey` reads it —
    /// "return", "back", "Volume Up"; an unknown one is refused here, before
    /// any request, so the string boundary is not a way to send nonsense on.
    pub async fn press_key(
        &self,
        key: String,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), DriveError> {
        let key = KeyName::from_name(&key).map_err(|e| refused(e.to_string()))?;
        until_cancelled(cancel, async {
            self.session
                .driver()
                .press_key(key)
                .await
                .map_err(BindingFailure::from)
        })
        .await
    }

    /// Swipe once across the middle of the screen. `direction` is the way
    /// the finger travels — "up", "down", "left" or "right" — so "up" drags
    /// the content up and brings what is below into view.
    pub async fn swipe_once(
        &self,
        direction: String,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), DriveError> {
        let direction = direction
            .parse::<SwipeDirection>()
            .map_err(|e| refused(e.to_string()))?;
        let (from, to) = direction.finger_path();
        let driver = self.session.driver();
        until_cancelled(cancel, async {
            match driver.swipe_at_norm_coord(from, to).await {
                Ok(()) => Ok(()),
                Err(e) => Err(driver.failure(swipe_refusal_for(e, CALLER, from, to)).await),
            }
        })
        .await
    }

    /// System alerts and permission dialogs currently on screen, as JSON.
    pub async fn system_popups(
        &self,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<String, DriveError> {
        let popups = self
            .told(cancel, self.session.driver().system_popups())
            .await?;
        serde_json::to_string(&popups)
            .map_err(|e| unencoded(format!("could not encode the popups: {e}")))
    }

    /// Relaunch the session's app.
    ///
    /// This is a plain relaunch. Clearing state before relaunch is
    /// launch-fresh orchestration, which lives on the host (simctl/adb) and
    /// not on this device-side boundary.
    pub async fn relaunch_app(&self, cancel: Option<Arc<CancelToken>>) -> Result<(), DriveError> {
        self.told(cancel, self.session.relaunch()).await
    }

    /// Renew the session's activation, so the app stays foregrounded across a
    /// long-running flow.
    pub async fn renew_activation(
        &self,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), DriveError> {
        self.told(cancel, self.session.renew_activation()).await
    }

    /// Close the session, releasing the runner's cached app binding.
    /// Idempotent — closing an already-closed session is not an error.
    pub async fn close(&self, cancel: Option<Arc<CancelToken>>) -> Result<(), DriveError> {
        self.told(cancel, self.session.close()).await
    }
}

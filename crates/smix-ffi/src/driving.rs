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

mod cancel;
mod error;
mod typed_read;

use std::sync::Arc;
use std::time::Duration;

use cancel::until_cancelled;
pub use error::DriveError;
use error::{refused, unencoded};
use smix_driver::TypedAsk;
use smix_driver::binding::{BindingDriver, BindingFailure, BindingSession};
use smix_driver::tv_swipe::swipe_refusal_for;
use smix_input::tv_swipe::SwipeEntry;
use smix_input::{KeyName, SwipeDirection};
use tokio_util::sync::CancellationToken;
pub use typed_read::TypedReadFfi;

/// Whose spelling a refusal is written in. The Kotlin SDK loads this
/// library on Android only; every other build is the Swift SDK's.
const CALLER: SwipeEntry = if cfg!(target_os = "android") {
    SwipeEntry::Kotlin
} else {
    SwipeEntry::Swift
};

fn asking(reads: Option<String>, secret: bool) -> TypedAsk {
    TypedAsk {
        reads,
        secret,
        ..Default::default()
    }
}

/// The identifier a fill of `selector_json` on the screen `tree_json` taps
/// and fills by: the first match's, empty when that match has none. `None`
/// when nothing matches.
///
/// Throws, before any request, when no match with that identifier is a text
/// field or holds one and another element carries it too, unless two or more
/// text fields go by it: the runner refuses that fill itself.
/// With `secret` the failure shows no label, text or value of the screen.
#[uniffi::export]
pub fn fill_identifier(
    tree_json: String,
    selector_json: String,
    secret: bool,
) -> Result<Option<String>, DriveError> {
    Ok(smix_driver::binding::fill_identifier(
        &tree_json,
        &selector_json,
        secret,
    )?)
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

    /// The accessibility tree, as JSON: its root node, in the form
    /// `resolve_selector` takes. Which reader it came from is not said.
    ///
    /// JSON rather than a typed tree: `A11yNode` is recursive, and the
    /// selector core on this same boundary already takes the tree as JSON.
    pub async fn tree(&self, cancel: Option<Arc<CancelToken>>) -> Result<String, DriveError> {
        let client = &self.client;
        let tree =
            until_cancelled(cancel, async { client.told(client.tree().await).await }).await?;
        serde_json::to_string(&tree.root)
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
    /// runner found one to tap; fails with `NOT_VISIBLE` when the runner's
    /// last look saw it and the runner reported it not hittable, and with
    /// `SCREEN_NOT_READ` when the runner's time ran out before any look was read.
    ///
    /// The runner looks for it for `look_bound_ms`: its last look begins at
    /// or after that and runs whole, so zero is one look.
    ///
    /// This is how the SDKs tap: they resolve a selector to an id and pass
    /// it here, so no coordinate crosses the boundary. There is deliberately
    /// no absolute-pixel tap — the runner does not take one.
    pub async fn tap_by_id(
        &self,
        id: String,
        look_bound_ms: u64,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<bool, DriveError> {
        let look_for = Duration::from_millis(look_bound_ms);
        until_cancelled(cancel, self.session.driver().tap_by_id(&id, look_for)).await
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

    /// Empty the field the caller tapped, type `text` into it, and return
    /// what the field read.
    ///
    /// `tapped_id` is the identifier of that field; an empty one is refused
    /// before any request. Nothing is typed when the runner still saw text in
    /// the field after clearing it, or did not see the keyboard focus in it.
    /// A runner older than this library can type without seeing it there:
    /// unless the reading's focus judgment is `in` or `inBox`, the text may
    /// then have gone to another field, and the reading is not `matched`. A
    /// cancelled call may already have emptied the field or typed into it.
    pub async fn fill(
        &self,
        text: String,
        tapped_id: String,
        reads: Option<String>,
        secret: bool,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<TypedReadFfi, DriveError> {
        let ask = asking(reads, secret);
        let call = self.session.driver().fill(&tapped_id, &text, &ask);
        until_cancelled(cancel, call).await.map(TypedReadFfi::from)
    }

    /// Type where the keyboard focus is, after what is there, and return
    /// what the field read.
    ///
    /// `tapped_id` names the element the caller tapped for this text: nothing
    /// is typed when the runner did not see the keyboard focus in it. A
    /// runner older than this library can type without seeing it there:
    /// unless the reading's focus judgment is `in` or `inBox`, the text may
    /// then have gone to another field, and the reading is not `matched`. An
    /// empty one is refused before any request. `None` types into whatever
    /// holds the focus without asking the runner to judge it.
    pub async fn input_text(
        &self,
        text: String,
        reads: Option<String>,
        secret: bool,
        tapped_id: Option<String>,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<TypedReadFfi, DriveError> {
        let ask = asking(reads, secret);
        let call = self
            .session
            .driver()
            .input_text(&text, &ask, tapped_id.as_deref());
        until_cancelled(cancel, call).await.map(TypedReadFfi::from)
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

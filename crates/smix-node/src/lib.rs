//! napi-rs binding of the smix wire client for the TypeScript/Node SDK.
//!
//! Shares the session and drive operations with the UniFFI bindings.

mod rejection;
mod resolve;
pub use resolve::{
    fill_identifier, resolve_selector, resolve_selector_count, resolve_selector_labels,
    screen_unread,
};
mod touch;
mod typed_read;
pub use typed_read::TypedRead;

use std::sync::Arc;
use std::time::Duration;

use napi::Env;
use napi::bindgen_prelude::PromiseRaw;
use napi_derive::napi;
use rejection::{Rejection, settle, told};
use smix_driver::TypedAsk;
use smix_driver::binding::{BindingDriver, BindingFailure, BindingSession};
use smix_input::{KeyName, SwipeDirection};
use touch::{swiped, tap};

/// `lookBoundMs` as the client takes it. A JS number can be anything, and
/// napi would wrap or truncate one that is not a `u32`.
fn look_bound(ms: f64) -> Result<Duration, Rejection> {
    if !ms.is_finite() || ms < 0.0 || ms.fract() != 0.0 {
        return Err(Rejection::refused(format!(
            "tapById: lookBoundMs {ms} is not a whole number of milliseconds from 0 up"
        )));
    }
    // a whole number past u64 saturates, and the client refuses it as too long
    Ok(Duration::from_millis(ms as u64))
}

fn asking(reads: Option<String>, secret: Option<bool>) -> TypedAsk {
    TypedAsk {
        reads,
        secret: secret.unwrap_or_default(),
        ..Default::default()
    }
}

/// A runner on this machine. A call that fails rejects with an `Error`
/// whose `message` is the failure's own words, beside which `code` is the
/// failure code the CLI gives the same error (`DRIVER_ERROR`,
/// `ELEMENT_NOT_FOUND`, …; `null` for a value refused before any
/// request), `cause` says whose failure it is (`smix`, `app`, `server`,
/// `host`, `device`, `flow` or `unknown`) and `hint` is what to do next, or
/// `null`.
#[napi]
pub struct SmixNodeDriver {
    client: Arc<BindingDriver>,
}

#[napi]
impl SmixNodeDriver {
    /// Build a driver aimed at a runner on `port`. Construction connects to
    /// nothing — it only builds the reqwest-backed client — so a never-served
    /// port is fine until the first call. `port` is `u32` because napi has no
    /// native `u16`; the client's port is `u16`, so the boundary narrows here,
    /// and a number past 65535 is refused rather than wrapped to another port.
    #[napi(constructor)]
    pub fn new(port: u32) -> napi::Result<Self> {
        let port = u16::try_from(port).map_err(|_| {
            napi::Error::from_reason(format!("port {port} is not a TCP port (0..=65535)"))
        })?;
        Ok(Self {
            client: Arc::new(BindingDriver::new(port)),
        })
    }

    /// Tap the normalized point `(nx, ny)` (each 0..1) and return the hit
    /// chain as JSON — the named elements containing the point, innermost
    /// first, the same `TapAtCoordResult` the wire returns. JSON string
    /// rather than a marshaled struct keeps C1's boundary minimal; the Node
    /// side reads `.chain`.
    #[napi(ts_return_type = "Promise<string>")]
    pub fn tap_at_coord<'env>(
        &self,
        env: &'env Env,
        nx: f64,
        ny: f64,
    ) -> napi::Result<PromiseRaw<'env, String>> {
        let client = Arc::clone(&self.client);
        settle(env, async move { tap(&client, nx, ny).await }, Ok)
    }

    /// Swipe between two normalised points, the authorised coordinate
    /// escape hatch for swipe (§9 #3). Two points rather than one: a
    /// swipe is a path, and tap's single-point shape does not describe
    /// one.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn swipe_at_coord<'env>(
        &self,
        env: &'env Env,
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    ) -> napi::Result<PromiseRaw<'env, ()>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { swiped(&client, (from_x, from_y), (to_x, to_y)).await },
            Ok,
        )
    }

    /// Tap the element with accessibility identifier `id`. Returns whether a
    /// matching element was found and tapped — selectors resolve to an id in
    /// the SDK layer, so no selector crosses the boundary (parity with the
    /// UniFFI surface). The runner looks for it for `lookBoundMs`: its last
    /// look begins at or after that and runs whole, so zero is one look.
    /// A bound that is not a whole number of milliseconds from zero up is
    /// refused before any request. Rejects with code `NOT_VISIBLE` when the
    /// runner's last look saw the element and the runner reported it not
    /// hittable, and with `SCREEN_NOT_READ` when the runner's time ran out
    /// before any look was read.
    #[napi(ts_return_type = "Promise<boolean>")]
    pub fn tap_by_id<'env>(
        &self,
        env: &'env Env,
        id: String,
        look_bound_ms: f64,
    ) -> napi::Result<PromiseRaw<'env, bool>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move {
                let look_for = look_bound(look_bound_ms)?;
                client
                    .tap_by_id(&id, look_for)
                    .await
                    .map_err(Rejection::from)
            },
            Ok,
        )
    }

    /// Empty the field the caller tapped, type `text` into it, and return
    /// what the field read. `tappedId` is the identifier of that field; an
    /// empty one is refused before any request. Nothing is typed when the
    /// runner still saw text in the field after clearing it, or did not see
    /// the keyboard focus in it. A runner older than this addon can type
    /// without seeing it there: unless `focusJudged` is `in` or `inBox`, the
    /// text may then have gone to another field, and the reading is not
    /// `matched`.
    #[napi(ts_return_type = "Promise<TypedRead>")]
    pub fn fill<'env>(
        &self,
        env: &'env Env,
        text: String,
        tapped_id: String,
        reads: Option<String>,
        secret: Option<bool>,
    ) -> napi::Result<PromiseRaw<'env, TypedRead>> {
        let client = Arc::clone(&self.client);
        let ask = asking(reads, secret);
        settle(
            env,
            async move {
                client
                    .fill(&tapped_id, &text, &ask)
                    .await
                    .map_err(Rejection::from)
            },
            |read| Ok(TypedRead::from(read)),
        )
    }

    /// Type `text` where the keyboard focus is, after what is there, and
    /// return what the field read. Pass the id the caller tapped for this
    /// text and nothing is typed when the runner did not see the keyboard
    /// focus in it. A runner older than this addon can type without seeing it
    /// there: unless `focusJudged` is `in` or `inBox`, the text may then have
    /// gone to another field, and the reading is not `matched`. An empty one
    /// is refused before any request.
    #[napi(ts_return_type = "Promise<TypedRead>")]
    pub fn input_text<'env>(
        &self,
        env: &'env Env,
        text: String,
        reads: Option<String>,
        secret: Option<bool>,
        tapped_id: Option<String>,
    ) -> napi::Result<PromiseRaw<'env, TypedRead>> {
        let client = Arc::clone(&self.client);
        let ask = asking(reads, secret);
        settle(
            env,
            async move {
                client
                    .input_text(&text, &ask, tapped_id.as_deref())
                    .await
                    .map_err(Rejection::from)
            },
            |read| Ok(TypedRead::from(read)),
        )
    }

    /// Press a key by name, read as a flow's `pressKey` reads it (e.g.
    /// `return`, `back`, `Volume Up`). The keyboard diagnostic payload is dropped —
    /// fire-and-return, matching the UniFFI surface.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn press_key<'env>(
        &self,
        env: &'env Env,
        key: String,
    ) -> napi::Result<PromiseRaw<'env, ()>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move {
                let key = KeyName::from_name(&key).map_err(Rejection::refused)?;
                client
                    .press_key(key)
                    .await
                    .map_err(|e| Rejection::from(BindingFailure::from(e)))
            },
            Ok,
        )
    }

    /// Swipe once across the middle of the screen. `direction` is the way
    /// the finger travels (`up`/`down`/`left`/`right`): `up` drags the
    /// content up and brings what is below into view.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn swipe<'env>(
        &self,
        env: &'env Env,
        direction: String,
    ) -> napi::Result<PromiseRaw<'env, ()>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move {
                let direction = direction
                    .parse::<SwipeDirection>()
                    .map_err(Rejection::refused)?;
                let (from, to) = direction.finger_path();
                swiped(&client, from, to).await
            },
            Ok,
        )
    }

    /// Snapshot the accessibility tree as JSON — the full scope (`None`), the
    /// same convention as the UniFFI surface. The Node side parses it.
    #[napi(ts_return_type = "Promise<string>")]
    pub fn snapshot_tree<'env>(&self, env: &'env Env) -> napi::Result<PromiseRaw<'env, String>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { told(&client, client.tree().await).await },
            |tree| serde_json::to_string(&tree).map_err(Rejection::unencoded),
        )
    }

    /// The system popups currently on screen, as JSON.
    #[napi(ts_return_type = "Promise<string>")]
    pub fn system_popups<'env>(&self, env: &'env Env) -> napi::Result<PromiseRaw<'env, String>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { told(&client, client.system_popups().await).await },
            |popups| serde_json::to_string(&popups).map_err(Rejection::unencoded),
        )
    }

    /// Open a session bound to `bundle_id` and return a handle for the
    /// lifecycle verbs. Opening leaves foreground activation to the caller.
    #[napi(ts_return_type = "Promise<SmixNodeSession>")]
    pub fn open_session<'env>(
        &self,
        env: &'env Env,
        bundle_id: String,
    ) -> napi::Result<PromiseRaw<'env, SmixNodeSession>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { told(&client, client.open_session(bundle_id).await).await },
            |session| {
                Ok(SmixNodeSession {
                    session: Arc::new(session),
                })
            },
        )
    }
}

/// A handle to an open runner session for app lifecycle and scoped touches.
/// A call that fails rejects as a [`SmixNodeDriver`] call does.
#[napi]
pub struct SmixNodeSession {
    session: Arc<BindingSession>,
}

#[napi]
impl SmixNodeSession {
    /// Tap a normalized point using this session for the screen reads and touch.
    #[napi(ts_return_type = "Promise<string>")]
    pub fn tap_at_coord<'env>(
        &self,
        env: &'env Env,
        nx: f64,
        ny: f64,
    ) -> napi::Result<PromiseRaw<'env, String>> {
        let session = Arc::clone(&self.session);
        settle(env, async move { tap(session.driver(), nx, ny).await }, Ok)
    }

    /// Launch (or relaunch fresh) the session's app.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn launch_app<'env>(&self, env: &'env Env) -> napi::Result<PromiseRaw<'env, ()>> {
        let session = Arc::clone(&self.session);
        settle(
            env,
            async move { told(session.driver(), session.launch().await).await },
            Ok,
        )
    }

    /// Terminate the session's app.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn terminate_app<'env>(&self, env: &'env Env) -> napi::Result<PromiseRaw<'env, ()>> {
        let session = Arc::clone(&self.session);
        settle(
            env,
            async move { told(session.driver(), session.terminate().await).await },
            Ok,
        )
    }

    /// Terminate and relaunch the session's app in one cycle.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn relaunch_app<'env>(&self, env: &'env Env) -> napi::Result<PromiseRaw<'env, ()>> {
        let session = Arc::clone(&self.session);
        settle(
            env,
            async move { told(session.driver(), session.relaunch().await).await },
            Ok,
        )
    }
}

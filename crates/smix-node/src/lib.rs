//! napi-rs binding of the smix wire client for the TypeScript/Node SDK.
//!
//! Shares the session and drive operations with the UniFFI bindings.

use std::future::Future;
use std::sync::Arc;

use napi::bindgen_prelude::JsObjectValue;
use napi::bindgen_prelude::{PromiseRaw, ToNapiValue};
use napi::{Env, JsValue};
use napi_derive::napi;
use smix_driver::binding::{BindingDriver, BindingFailure, BindingSession, RunnerTransportError};
use smix_driver::tv_swipe::swipe_refusal_for;
use smix_input::tv_swipe::SwipeEntry;
use smix_input::{KeyName, SwipeDirection};
use smix_selector_resolver::json::{Query, QueryError};

/// A failed call as the JS caller reads it: an `Error` whose `message` is
/// the error's own words, with `code`, `cause` and `hint` beside it.
struct Rejection {
    message: String,
    /// `None` for a value refused before any request.
    code: Option<&'static str>,
    cause: &'static str,
    hint: Option<String>,
}

impl From<BindingFailure> for Rejection {
    fn from(failure: BindingFailure) -> Self {
        Rejection {
            message: failure.message,
            code: Some(failure.code.as_str()),
            cause: failure.cause.as_str(),
            hint: failure.hint,
        }
    }
}

impl Rejection {
    /// A value the caller passed, refused before any request.
    fn refused(message: impl ToString) -> Self {
        Rejection {
            message: message.to_string(),
            code: None,
            cause: "flow",
            hint: None,
        }
    }

    /// A runner's answer this side could not write out again as JSON.
    fn unencoded(e: serde_json::Error) -> Self {
        Rejection {
            message: e.to_string(),
            code: None,
            cause: "smix",
            hint: None,
        }
    }

    fn into_error(self, env: &Env) -> napi::Error {
        let mut error = match env.create_error(napi::Error::from_reason(self.message)) {
            Ok(error) => error,
            Err(e) => return e,
        };
        let set = error
            .set_named_property("code", self.code)
            .and_then(|()| error.set_named_property("cause", self.cause))
            .and_then(|()| error.set_named_property("hint", self.hint));
        match set {
            Ok(()) => napi::Error::from(error.to_unknown()),
            Err(e) => e,
        }
    }
}

/// The promise of `call`, its value made by `done`. A failure rejects it
/// with the `Error` a [`Rejection`] builds.
fn settle<'env, T, V>(
    env: &'env Env,
    call: impl Future<Output = Result<T, Rejection>> + Send + 'static,
    done: impl FnOnce(T) -> Result<V, Rejection> + 'static,
) -> napi::Result<PromiseRaw<'env, V>>
where
    T: Send + 'static,
    V: ToNapiValue,
{
    env.spawn_future_with_callback(async move { Ok(call.await) }, move |env, settled| {
        settled.and_then(done).map_err(|r| r.into_error(env))
    })
}

/// `sent`, or the failure its error is.
async fn told<T: Send>(
    driver: &BindingDriver,
    sent: Result<T, RunnerTransportError>,
) -> Result<T, Rejection> {
    driver.told(sent).await.map_err(Rejection::from)
}

/// A swipe's failure: a television's refusal names the key press to write.
async fn swiped(driver: &BindingDriver, from: (f64, f64), to: (f64, f64)) -> Result<(), Rejection> {
    match driver.swipe_at_norm_coord(from, to).await {
        Ok(()) => Ok(()),
        Err(e) => Err(driver
            .failure(swipe_refusal_for(e, SwipeEntry::Node, from, to))
            .await
            .into()),
    }
}

async fn tap(driver: &BindingDriver, nx: f64, ny: f64) -> Result<String, Rejection> {
    let (_, hit) = driver
        .tap_at_norm_coord(nx, ny)
        .await
        .map_err(|e| Rejection::from(BindingFailure::from(e)))?;
    serde_json::to_string(&hit).map_err(Rejection::unencoded)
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
    /// UniFFI surface).
    #[napi(ts_return_type = "Promise<boolean>")]
    pub fn tap_by_id<'env>(
        &self,
        env: &'env Env,
        id: String,
    ) -> napi::Result<PromiseRaw<'env, bool>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { told(&client, client.tap_by_id(&id).await).await },
            Ok,
        )
    }

    /// Type `text` into the focused element.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn input_text<'env>(
        &self,
        env: &'env Env,
        text: String,
    ) -> napi::Result<PromiseRaw<'env, ()>> {
        let client = Arc::clone(&self.client);
        settle(
            env,
            async move { told(&client, client.input_text(&text).await).await },
            Ok,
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

fn query_err(error: QueryError) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

/// Resolve a selector against a tree and return the matched identifiers.
/// Index modifiers pick a single result; otherwise every match's id.
#[napi]
pub fn resolve_selector(tree_json: String, selector_json: String) -> napi::Result<Vec<String>> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .identifiers())
}

/// Count selector matches against a tree (ignores index modifiers, matching
/// Playwright "match all" semantics).
#[napi]
pub fn resolve_selector_count(tree_json: String, selector_json: String) -> napi::Result<u32> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .count())
}

/// Resolve a selector and return each match's accessibility label (empty
/// string where a match has none), aligned 1:1 with the match set.
#[napi]
pub fn resolve_selector_labels(
    tree_json: String,
    selector_json: String,
) -> napi::Result<Vec<String>> {
    Ok(Query::parse(&tree_json, &selector_json)
        .map_err(query_err)?
        .labels())
}

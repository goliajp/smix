//! napi-rs binding of the smix wire client for the TypeScript/Node SDK.
//!
//! Shares the session and drive operations with the UniFFI bindings.

use std::sync::Arc;

use napi_derive::napi;
use smix_driver::binding::{BindingDriver, BindingSession, RunnerTransportError};
use smix_driver::tv_swipe::swipe_refusal_for;
use smix_input::tv_swipe::SwipeEntry;
use smix_input::{KeyName, SwipeDirection};
use smix_selector_resolver::json::{Query, QueryError};

/// A wire transport failure is a cross-language contract report, not a
/// defensive catch — the JS caller needs the reason, so it surfaces as a
/// rejected Promise rather than a swallowed error.
fn transport_err(e: RunnerTransportError) -> napi::Error {
    napi::Error::from_reason(e.to_string())
}

/// A swipe's failure: a television's refusal names the key press to write.
fn swipe_err(e: RunnerTransportError, from: (f64, f64), to: (f64, f64)) -> napi::Error {
    transport_err(swipe_refusal_for(e, SwipeEntry::Node, from, to))
}

/// A serialization failure of a wire type is a programmer error (the type
/// derives Serialize); it still crosses the boundary as a reason string
/// rather than panicking the Node process.
fn json_err(e: serde_json::Error) -> napi::Error {
    napi::Error::from_reason(e.to_string())
}

async fn tap_json(driver: &BindingDriver, nx: f64, ny: f64) -> napi::Result<String> {
    let (_, hit) = driver
        .tap_at_norm_coord(nx, ny)
        .await
        .map_err(|e| napi::Error::from_reason(e.to_string()))?;
    serde_json::to_string(&hit).map_err(json_err)
}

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
    #[napi]
    pub async fn tap_at_coord(&self, nx: f64, ny: f64) -> napi::Result<String> {
        tap_json(&self.client, nx, ny).await
    }

    /// Swipe between two normalised points, the authorised coordinate
    /// escape hatch for swipe (§9 #3). Two points rather than one: a
    /// swipe is a path, and tap's single-point shape does not describe
    /// one.
    #[napi]
    pub async fn swipe_at_coord(
        &self,
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    ) -> napi::Result<()> {
        let client = Arc::clone(&self.client);
        client
            .swipe_at_norm_coord((from_x, from_y), (to_x, to_y))
            .await
            .map_err(|e| swipe_err(e, (from_x, from_y), (to_x, to_y)))
    }

    /// Tap the element with accessibility identifier `id`. Returns whether a
    /// matching element was found and tapped — selectors resolve to an id in
    /// the SDK layer, so no selector crosses the boundary (parity with the
    /// UniFFI surface).
    #[napi]
    pub async fn tap_by_id(&self, id: String) -> napi::Result<bool> {
        let client = Arc::clone(&self.client);
        client.tap_by_id(&id).await.map_err(transport_err)
    }

    /// Type `text` into the focused element.
    #[napi]
    pub async fn input_text(&self, text: String) -> napi::Result<()> {
        let client = Arc::clone(&self.client);
        client.input_text(&text).await.map_err(transport_err)
    }

    /// Press a key by name, read as a flow's `pressKey` reads it (e.g.
    /// `return`, `back`, `Volume Up`). The keyboard diagnostic payload is dropped —
    /// fire-and-return, matching the UniFFI surface.
    #[napi]
    pub async fn press_key(&self, key: String) -> napi::Result<()> {
        let key = KeyName::from_name(&key).map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let client = Arc::clone(&self.client);
        client
            .press_key(key)
            .await
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        Ok(())
    }

    /// Swipe once across the middle of the screen. `direction` is the way
    /// the finger travels (`up`/`down`/`left`/`right`): `up` drags the
    /// content up and brings what is below into view.
    #[napi]
    pub async fn swipe(&self, direction: String) -> napi::Result<()> {
        let direction = direction
            .parse::<SwipeDirection>()
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let client = Arc::clone(&self.client);
        let (from, to) = direction.finger_path();
        client
            .swipe_at_norm_coord(from, to)
            .await
            .map_err(|e| swipe_err(e, from, to))
    }

    /// Snapshot the accessibility tree as JSON — the full scope (`None`), the
    /// same convention as the UniFFI surface. The Node side parses it.
    #[napi]
    pub async fn snapshot_tree(&self) -> napi::Result<String> {
        let client = Arc::clone(&self.client);
        let tree = client.tree().await.map_err(transport_err)?;
        serde_json::to_string(&tree).map_err(json_err)
    }

    /// The system popups currently on screen, as JSON.
    #[napi]
    pub async fn system_popups(&self) -> napi::Result<String> {
        let client = Arc::clone(&self.client);
        let popups = client.system_popups().await.map_err(transport_err)?;
        serde_json::to_string(&popups).map_err(json_err)
    }

    /// Open a session bound to `bundle_id` and return a handle for the
    /// lifecycle verbs. Opening leaves foreground activation to the caller.
    #[napi]
    pub async fn open_session(&self, bundle_id: String) -> napi::Result<SmixNodeSession> {
        let session = self
            .client
            .open_session(bundle_id)
            .await
            .map_err(transport_err)?;
        Ok(SmixNodeSession { session })
    }
}

/// A handle to an open runner session for app lifecycle and scoped touches.
#[napi]
pub struct SmixNodeSession {
    session: BindingSession,
}

#[napi]
impl SmixNodeSession {
    /// Tap a normalized point using this session for the screen reads and touch.
    #[napi]
    pub async fn tap_at_coord(&self, nx: f64, ny: f64) -> napi::Result<String> {
        tap_json(self.session.driver(), nx, ny).await
    }

    /// Launch (or relaunch fresh) the session's app.
    #[napi]
    pub async fn launch_app(&self) -> napi::Result<()> {
        self.session.launch().await.map_err(transport_err)
    }

    /// Terminate the session's app.
    #[napi]
    pub async fn terminate_app(&self) -> napi::Result<()> {
        self.session.terminate().await.map_err(transport_err)
    }

    /// Terminate and relaunch the session's app in one cycle.
    #[napi]
    pub async fn relaunch_app(&self) -> napi::Result<()> {
        self.session.relaunch().await.map_err(transport_err)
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

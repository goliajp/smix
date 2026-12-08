//! smix-mcp — MCP server exposing smix tools to Claude Code via stdio.
//!
//! # Connection model
//!
//! Each MCP server process binds to *one* simulator's runner. UDID and
//! runner port come from environment:
//! - `SMIX_RUNNER_PORT` (default: the simulator's runner as `smix_use` finds it, else the iOS runner default)
//! - `SMIX_UDID` (required for simctl-bound tools; sense+act tools without
//!   simctl don't need it)
//!
//! Claude Code or other MCP client launches this binary with stdio
//! transport; tools call into `smix_sdk::App` which fans out to driver +
//! runner-client + simctl.
//!
//! # Tools (MVP set)
//!
//! - `smix_describe` — return `ScreenDescription` of current screen
//! - `smix_tree` — return full A11yNode JSON
//! - `smix_find_text` — boolean existence of a text selector
//! - `smix_tap_text` — tap by text selector
//! - `smix_press_key` — press named key (Return / Tab / arrow keys)
//! - `smix_screenshot` — capture a PNG to a file (UDID-bound)

mod act_tools;
mod device_tools;
mod frames;
mod gestures;
mod idle_release;
mod read_tools;
mod stdio;
mod tap_report;

use rmcp::ErrorData as McpError;
use rmcp::ServiceExt;
use rmcp::handler::server::ServerHandler;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ProtocolVersion, ServerCapabilities, ServerConfig,
};
use rmcp::{tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use smix_mcp::{SelectorParams, chain_of, ocr_locales_of, ocr_text_of, point_of};
use smix_sdk::{App, KeyName};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Clone)]
pub(crate) struct SmixMcpService {
    /// The App every sense/act tool drives through. Replaced, not
    /// reconfigured, when `smix_use` changes device: an App is bound to a
    /// port at construction.
    app: Arc<Mutex<App>>,
    /// Which device this session chose, if any.
    ///
    /// Separate from `app` because the answer "none yet" has to be
    /// tellable. An App exists either way, and asking it produces a
    /// connection error that describes a symptom rather than the choice
    /// nobody made.
    session: Arc<smix_mcp::SessionState>,
    /// When the bound device last saw a command; see `idle_release`.
    activity: Arc<smix_mcp::idle::Activity>,
    /// Tool router populated by #[tool_router] macro; read by the
    /// macro-generated `serve` plumbing, not by hand-written code.
    #[allow(
        dead_code,
        reason = "The MCP tool router is consumed by the macro-generated service implementation"
    )]
    tool_router: ToolRouter<Self>,
}

/// Which device to drive, and optionally on which port and with which app.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct UseParams {
    /// The simulator: its UDID, as `smix_devices` reports it, or its alias
    /// or device name in this machine's registry.
    udid: String,
    /// Runner port. Unset: SMIX_RUNNER_PORT, the runner smix brought up on
    /// the simulator, its registered runnerPort, then the iOS runner default. Give a
    /// different one to drive two devices at once from separate sessions.
    #[serde(default)]
    port: Option<u16>,
    /// Bundle id the runner latches its XCUIApplication to. The runner
    /// refuses to start without one unless the caller opts into a default.
    #[serde(default)]
    bundle_id: Option<String>,
}

/// Typing needs two strings — which field, and what to put in it — so the
/// selector is nested rather than flattened. Flattened, its `text` (find the
/// field by its visible text) and the value to type collide on one key, and
/// the only correct-looking call, `{id, text}`, gets rejected as naming two
/// selectors.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct FillParams {
    /// Which field to type into. Give exactly one of id / text / label /
    /// role / ocrText — prefer id.
    target: SelectorParams,
    /// The text to type.
    text: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct BundleParams {
    /// The app's bundle id, e.g. com.example.app.
    bundle_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct PressKeyParams {
    /// Key name, read as a flow's `pressKey` reads it: `return`,
    /// `delete`, `back`, `home`, `volume up`, maestro's `Enter`, the
    /// arrows and the rest. Case, spaces, `_` and `-` do not matter; an
    /// unknown name is refused with the whole list.
    key: String,
}

/// The SDK's own no-UDID failure tells the caller to use `.with_udid(...)`
/// — a Rust API an MCP caller cannot reach. Say the thing they can do.
pub(crate) fn missing_udid_error() -> McpError {
    McpError::invalid_params(smix_mcp::UNBOUND_HINT, None)
}

/// Is any layer of a chain on screen, and which.
///
/// Every layer goes through the same split the single-selector path
/// takes, because a layer may be an `ocrText` and that never matches in
/// the tree. Not iterating — handing the chain to `App::find` — is one
/// no instead of several tries, and it reads exactly like the thing not
/// being there.
pub(crate) async fn first_visible_layer(
    app: &smix_sdk::App,
    layers: &[smix_selector::Selector],
) -> Result<Option<usize>, McpError> {
    for (i, layer) in layers.iter().enumerate() {
        let seen = match ocr_text_of(layer) {
            Some(needle) => app
                .find_by_text_ocr(needle, ocr_locales_of(layer))
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?
                .is_some(),
            None => app
                .find(layer)
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?,
        };
        if seen {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

#[tool_router]
impl SmixMcpService {
    fn new(app: App, session: smix_mcp::SessionState) -> Self {
        Self {
            app: Arc::new(Mutex::new(app)),
            session: Arc::new(session),
            activity: Arc::default(),
            tool_router: Self::tool_router()
                + Self::gesture_router()
                + Self::frame_router()
                + Self::device_router()
                + Self::read_router()
                + Self::act_router(),
        }
    }

    /// The App, once a device has been chosen for this session.
    ///
    /// Every sense and act tool goes through here so that "no device
    /// bound" is answered by naming `smix_use`, rather than by whatever
    /// connection error the first call happens to produce. Locks before
    /// reading the binding: the idle watch lets a device go under this lock.
    async fn bound_app(&self) -> Result<tokio::sync::MutexGuard<'_, App>, McpError> {
        let app = self.app.lock().await;
        let bound = self
            .session
            .require()
            .map_err(|hint| McpError::invalid_params(hint, None))?;
        self.note_command(&app, &bound.udid);
        Ok(app)
    }

    /// Same, mutably.
    async fn bound_app_mut(&self) -> Result<tokio::sync::MutexGuard<'_, App>, McpError> {
        self.bound_app().await
    }

    #[tool(description = "Snapshot the runner's runtime state: recent simctl \
            invocations, open app sessions, sim-health, supervisor pid, uptime, \
            and the app-alive / session lifecycle counters. Read-only diagnosis. \
            Needs a device bound (smix_use); does not need an app session.")]
    /// CLI: smix diagnostic dump
    async fn smix_diagnostic_dump(&self) -> Result<CallToolResult, McpError> {
        let app = self.bound_app().await?;
        let client = app.http_runner_client().ok_or_else(|| {
            McpError::internal_error(
                "this session's driver is not backed by an HTTP runner",
                None,
            )
        })?;
        let dump = client
            .diagnostic_dump()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let json = serde_json::to_string_pretty(&dump).unwrap_or_default();
        Ok(CallToolResult::success(vec![ContentBlock::text(json)]))
    }

    #[tool(
        description = "Which device this session is bound to (udid, port), and \
            whether anything is bound yet. Read-only, and the one tool that \
            works with nothing bound — it answers 'what am I driving?' that \
            smix_use sets up. Does not open or close sessions."
    )]
    /// CLI: smix session state
    async fn smix_session_state(&self) -> Result<CallToolResult, McpError> {
        let json = smix_mcp::session_state_report(self.session.current().as_ref());
        Ok(CallToolResult::success(vec![ContentBlock::text(json)]))
    }
}

/// Read a swipe direction the way an agent writes one.
///
/// The value names what content to see, not the finger's path — both runners
/// map it to the inverse gesture, which is why "down" reveals what is below.
#[tool_handler(router = self.tool_router)]
impl ServerHandler for SmixMcpService {
    fn get_info(&self) -> ServerConfig {
        let mut impl_info = Implementation::from_build_env();
        impl_info.name = "smix-mcp".into();
        impl_info.title = Some("smix (Rust)".into());
        impl_info.version = env!("CARGO_PKG_VERSION").into();

        let mut info = ServerConfig::default();
        info.protocol_version = ProtocolVersion::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info.server_info = impl_info;
        // The first thing an agent reads. It named smix_find_text and
        // smix_tap_text until those tools were generalized away — an
        // introduction advertising tools that no longer exist.
        info.instructions = Some(format!(
            "This MCP server drives one iOS Simulator. smix itself reaches further — \
             its CLI drives Android emulators and registered physical devices too \
             (`smix run`, `smix fill`, `smix find`, `smix tree` take a `--device`); \
             use the `smix` CLI directly for Android or a phone. Through this server: \
             smix_devices lists the simulators, smix_use {{ udid, bundleId }} binds one \
             and brings its runner up, smix_launch_app opens the session the other \
             tools drive through. Then smix_describe to see what is on screen and learn \
             the element ids, smix_tap / smix_fill / smix_press_key to interact, and \
             smix_assert_visible to check. Name elements with exactly one of id / \
             text / label / role / ocrText — prefer id, which survives copy edits and \
             translation. Failures come back with near-miss suggestions and the \
             elements that were on screen; read them rather than guessing again. \
             SMIX_UDID in the server config binds a simulator at startup instead of \
             smix_use. For either binding, SMIX_RUNNER_PORT overrides the live runner's port, \
             followed by the registered runnerPort and finally the iOS default ({}).",
            smix_runner_wire::DEFAULT_IOS_RUNNER_PORT
        ));
        info
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if stdio::answered_version() {
        return Ok(());
    }

    // SMIX_UDID names the simulator the way smix_use does: a UDID, or an
    // alias or device name in this machine's registry. A name that leads
    // nowhere leaves the session unbound, and the reason goes to stderr.
    // a port variable that is not a port stops the server here, before a
    // client is told it can drive anything
    let env_port = smix_target::env_port_here()?;
    let bound = std::env::var("SMIX_UDID").ok().and_then(|name| {
        smix_mcp::resolve_use(&name, None)
            .inspect_err(|why| eprintln!("smix-mcp: SMIX_UDID={name} binds nothing: {why}"))
            .ok()
    });
    let port = bound.as_ref().map_or(
        env_port.unwrap_or(smix_runner_wire::DEFAULT_IOS_RUNNER_PORT),
        |(_, port)| *port,
    );
    let udid = bound.map(|(udid, _)| udid);

    // Lazy on purpose: the MCP client launches this server at ITS
    // startup, usually before anyone has run `smix runner up`. Dying
    // here left a dead server for the whole client session; now the
    // first tool call reports the runner story instead.
    let mut app = App::connect_to_runner_lazy(port, udid.as_deref());
    if let Some(udid) = &udid {
        app = app.with_udid(udid.clone());
    }

    let idle = smix_mcp::idle::limit_from(std::env::var(smix_mcp::idle::IDLE_ENV).ok().as_deref())?;
    let session = smix_mcp::SessionState::from_env(udid, port);
    let service = SmixMcpService::new(app, session);
    if let Some(limit) = idle {
        tokio::spawn(idle_release::watch(service.clone(), limit));
    }
    let server = service.serve(stdio::protocol()?).await?;
    server.waiting().await?;
    Ok(())
}

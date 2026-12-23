//! smix-mcp — MCP server exposing smix tools to Claude Code via stdio.
//!
//! # Connection model
//!
//! Each MCP server process drives *one* device at a time, an iOS simulator
//! or an Android emulator. `smix_use` chooses it, or the environment does:
//! - `SMIX_UDID` (the device bound at startup)
//! - `SMIX_RUNNER_PORT` (default: the device's runner as `smix_use` finds it, else its platform's default)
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
mod data_tools;
mod frames;
mod gestures;
mod idle_release;
mod more_tools;
mod read_tools;
mod stdio;
mod use_tools;

use smix_mcp::tap_report;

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
use smix_mcp::{SelectorParams, chain_of, ocr_text_of, point_of};
use smix_sdk::{App, KeyAsked};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub(crate) struct SmixMcpService {
    /// The App every sense/act tool drives through. Replaced, not
    /// reconfigured, when `smix_use` changes device: an App is bound to a
    /// port at construction. None until a device is bound.
    app: Arc<Mutex<Option<App>>>,
    /// Which device this session chose, if any.
    ///
    /// Separate from `app` because the answer "none yet" has to be
    /// tellable: a connection error describes a symptom rather than the
    /// choice nobody made.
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
    /// The device: its udid as `smix_devices` reports it (a simulator's
    /// UDID, an emulator's serial), or its alias or device name in this
    /// machine's registry.
    udid: String,
    /// Runner port. Unset: SMIX_RUNNER_PORT, the runner smix brought up on
    /// the device, its registered runnerPort, then its platform's default. Give a
    /// different one to drive two devices at once from separate sessions.
    #[serde(default)]
    port: Option<u16>,
    /// The app to drive: its bundle id on iOS, its package on Android.
    /// Nothing is started without it. On Android the app is started again when
    /// its runner is, and put in front when the runner was already up.
    #[serde(default)]
    bundle_id: Option<String>,
}

/// Typing needs two strings — which field, and what to put in it — so the
/// selector is nested rather than flattened. Flattened, its `text` (find the
/// field by its visible text) and the value to type collide on one key, and
/// the only correct-looking call, `{id, text}`, gets rejected as naming two
/// selectors.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct FillParams {
    /// Which field to type into. Give exactly one of id / text / label /
    /// role / ocrText — prefer id.
    target: SelectorParams,
    /// The text to type.
    text: String,
    /// What the field will read after typing, when it rewrites what it is given
    /// (a phone number it formats, letters it capitalises). Without it the field must read the text typed.
    reads: Option<String>,
    /// The text is a secret: results and errors give lengths only, never what the field reads.
    secret: Option<bool>,
    /// On iOS, send the keys even when the keyboard focus is not seen in the field: they can then
    /// go to another field, and old text may remain. On Android it changes how the characters are
    /// sent, not whether the focus is checked. For this call only.
    #[serde(default)]
    force_key_events: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct BundleParams {
    /// The app's bundle id, e.g. com.example.app.
    bundle_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct PressKeyParams {
    /// Key name, read as a flow's `pressKey` reads it: `return`, `delete`,
    /// `back`, `home`, `volume up`, `tab`, maestro's `Enter`, the arrows
    /// and the rest; or with `+` a combination, `shift+tab`. Case, spaces,
    /// `_` and `-` do not matter; an unknown name is refused with the list.
    key: String,
}

/// The SDK's own no-UDID failure tells the caller to use `.with_udid(...)`
/// — a Rust API an MCP caller cannot reach. Say the thing they can do.
pub(crate) fn missing_udid_error() -> McpError {
    McpError::invalid_params(smix_mcp::UNBOUND_HINT, None)
}

#[tool_router]
impl SmixMcpService {
    fn new(app: Option<App>, session: smix_mcp::SessionState) -> Self {
        Self {
            app: Arc::new(Mutex::new(app)),
            session: Arc::new(session),
            activity: Arc::default(),
            tool_router: Self::tool_router()
                + Self::gesture_router()
                + Self::frame_router()
                + Self::device_router()
                + Self::read_router()
                + Self::act_router()
                + Self::data_router()
                + Self::more_router(),
        }
    }

    /// The App, once a device has been chosen for this session.
    ///
    /// Every sense and act tool goes through here so that "no device
    /// bound" is answered by naming `smix_use`, rather than by whatever
    /// connection error the first call happens to produce. Locks before
    /// reading the binding: the idle watch lets a device go under this lock.
    async fn bound_app(&self) -> Result<tokio::sync::MappedMutexGuard<'_, App>, McpError> {
        let app = self.app.lock().await;
        let bound = self
            .session
            .require()
            .map_err(|hint| McpError::invalid_params(hint, None))?;
        let mut app = tokio::sync::MutexGuard::try_map(app, Option::as_mut)
            .map_err(|_| missing_udid_error())?;
        // before the lease: taking it is already in the way of the scope's holder
        smix_mcp::may_reach(bound.kind, &bound.udid)
            .map_err(|kept| McpError::invalid_params(kept.why().to_string(), None))?;
        smix_mcp::device_hold::take(&mut app, bound.kind, &bound.udid)
            .map_err(|why| McpError::internal_error(why, None))?;
        self.note_command(&app, &bound.udid);
        Ok(app)
    }

    /// Same, mutably.
    async fn bound_app_mut(&self) -> Result<tokio::sync::MappedMutexGuard<'_, App>, McpError> {
        self.bound_app().await
    }

    #[tool(
        description = "Snapshot the iOS runner's runtime state: recent simctl \
            invocations, open app sessions, sim-health, supervisor pid, uptime, \
            and the app-alive / session lifecycle counters. Read-only diagnosis. The Android runner \
            has no such state to give and is refused by name. \
            Needs a device bound (smix_use); does not need an app session."
    )]
    /// CLI: smix diagnostic dump
    async fn smix_diagnostic_dump(&self) -> Result<CallToolResult, McpError> {
        let app = self.bound_app().await?;
        if let Some(why) = smix_mcp::diagnostic_refused(app.driver().platform()) {
            return Err(McpError::invalid_params(why, None));
        }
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
        description = "Which device this session is bound to (udid, kind, platform, port), and \
            whether anything is bound yet. Read-only, and the one tool that \
            works with nothing bound — it answers 'what am I driving?' that \
            smix_use sets up. Does not open or close sessions."
    )]
    /// CLI: smix status
    async fn smix_session_state(&self) -> Result<CallToolResult, McpError> {
        let json = smix_mcp::session_state_report(self.session.current().as_ref());
        Ok(CallToolResult::success(vec![ContentBlock::text(json)]))
    }
}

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
            "This MCP server drives one device at a time: an iOS simulator, an Android \
             emulator, or an Android phone registered with `smix sim register`. Whether a phone is \
             registered is for its owner to decide: ask them, and never run that command on your \
             own. An emulator is \
             started with `smix sim boot` first; one started any other way is refused. An \
             iPhone or iPad is driven with the `smix` CLI (`smix run`, `smix fill`, \
             `smix find`, `smix tree` take a `--device`). Clearing an app's data on a phone is for \
             its owner to allow: ask them, and never run `smix sim allow-destructive` on your \
             own. Through this server: smix_devices lists the devices and which are usable, smix_use \
             {{ udid, bundleId }} binds one and brings its runner up, smix_launch_app launches \
             an app and points the other tools at it. Then smix_describe to see what is on screen and learn \
             the element ids, smix_tap / smix_fill / smix_press_key to interact, and \
             smix_assert_visible to check. Name elements with exactly one of id / \
             text / label / role / ocrText — prefer id, which survives copy edits and \
             translation. Failures come back with near-miss suggestions and the \
             elements that were on screen; read them rather than guessing again. \
             What is not a tool here is a `smix` command; the guide's MCP page lists which. \
             SMIX_UDID in the server config binds a device at startup instead of \
             smix_use. For either binding, SMIX_RUNNER_PORT overrides the live runner's port, \
             followed by the registered runnerPort and finally the default ({} on iOS, {} on Android).",
            smix_runner_wire::DEFAULT_IOS_RUNNER_PORT,
            smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT
        ));
        info
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if stdio::answered_version() {
        return Ok(());
    }
    // a refusal is read by a session, which ends nobody else's run
    smix_lease::holder::answers_a_session();

    // SMIX_UDID names the device the way smix_use does: a UDID, or an
    // alias or device name in this machine's registry. A name that leads
    // nowhere leaves the session unbound, and the reason goes to stderr.
    // a port variable that is not a port stops the server here, before a
    // client is told it can drive anything
    smix_target::env_port_here()?;
    let bound = std::env::var("SMIX_UDID").ok().and_then(|name| {
        smix_mcp::resolve_use(&name, None)
            .inspect_err(|why| eprintln!("smix-mcp: SMIX_UDID={name} binds nothing: {why}"))
            .ok()
    });

    // Lazy on purpose: the MCP client launches this server at ITS
    // startup, usually before anyone has run `smix runner up`. Dying
    // here left a dead server for the whole client session; now the
    // first tool call reports the runner story instead.
    let app = bound.as_ref().map(smix_mcp::app_for);

    let idle = smix_mcp::idle::limit_from(std::env::var(smix_mcp::idle::IDLE_ENV).ok().as_deref())?;
    let session = smix_mcp::SessionState::from_env(bound);
    let service = SmixMcpService::new(app, session);
    if let Some(limit) = idle {
        tokio::spawn(idle_release::watch(service.clone(), limit));
    }
    let server = service.serve(stdio::protocol()?).await?;
    server.waiting().await?;
    Ok(())
}

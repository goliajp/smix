//! What gets a screen out of the way or somewhere else: the keyboard put
//! away, a double tap, a URL opened.

use crate::act_tools::failure;
use crate::*;
use smix_mcp::read_back::{self, ReadBack};
use smix_mcp::{bounded, key_report, timeout};

/// What to open.
#[derive(Debug, Deserialize, JsonSchema)]
struct OpenUrlParams {
    /// The URL: a web address, or an app's own scheme or link, such as
    /// example://settings.
    url: String,
}

#[tool_router(router = more_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Put the on-screen keyboard away, for when it covers what comes next. With no keyboard up it succeeds and changes nothing. Then reads the tree until no keyboard is in it, for up to 2 s. Answers verified: true when a read found none; nothing after that read is looked at, so a field that takes the focus back can raise it again, and the structured result says readOnce: true. verified: false with the reason when the tree could not be read. Fails when a keyboard was still in the tree at every read, with read: true in the error's data, and when it could not be closed, as on a form whose only ways out are its submit key or a button: those are never pressed. Needs smix_use, then smix_launch_app."
    )]
    /// CLI: smix hide-keyboard
    async fn smix_hide_keyboard(&self) -> Result<CallToolResult, McpError> {
        let app = self.bound_app().await?;
        key_report::hide_keyboard(&app).await
    }

    #[tool(
        description = timeout::DOUBLE_TAP.describe("Tap an element or a point twice, close enough together to be one double tap: zoom a photo, select a word. Two calls of smix_tap are too far apart for that. Name the target like smix_tap, or give point for a place with nothing nameable; not a fallback chain. The bound covers finding the element. A double tap that missed its element fails (unless SMIX_TAP_HIT_MISMATCH=warn accepts a miss); one that went answers verified: false, because whether its landing could be compared is not handed back. Needs smix_use, then smix_launch_app.")
    )]
    /// CLI: none — the command line has no double tap; a flow writes doubleTapOn
    async fn smix_double_tap(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        if chain_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a double tap is two touches in one place; name one element or point, not a fallback chain",
                None,
            ));
        }
        let look = timeout::DOUBLE_TAP.bound(params.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        let tapped = bounded::double_tap(&app, &sel, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        let read = match tapped {
            bounded::Pressed::Point => ReadBack::unread(read_back::NO_TARGET),
            bounded::Pressed::Element => ReadBack::unread(read_back::DOUBLE_TAP),
        };
        let said = format!("double-tapped {}", smix_selector::describe_selector(&sel));
        tap_report::acted("smix_double_tap", said, &read)
    }

    #[tool(
        description = "Open a URL on the device: a web address, or an app's own scheme or link. The system picks the app that takes it. Always answers verified: false: what a URL opens is the app's or the system's choice, so look with smix_describe afterwards, and when another app came in front, call smix_launch_app for that one first. A URL is not judged: an app may do anything on one of its own, emptying its data included, and smix does not see that and asks nobody. A URL the system refused fails, with ok, cause and verb in the error's data. Needs a device bound with smix_use."
    )]
    /// CLI: smix sim openurl
    async fn smix_open_url(
        &self,
        Parameters(params): Parameters<OpenUrlParams>,
    ) -> Result<CallToolResult, McpError> {
        const VERB: &str = "smix_open_url";
        let app = self.bound_app().await?;
        app.open_url(&params.url)
            .await
            .map_err(|e| failure(VERB, &e))?;
        let read = ReadBack::unread(read_back::OPEN_URL);
        tap_report::acted(VERB, format!("opened: {}", params.url), &read)
    }
}

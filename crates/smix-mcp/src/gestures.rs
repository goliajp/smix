//! Gestures past a tap: swipe, scroll, long press and drag.

use rmcp::ErrorData as McpError;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use smix_input::SwipeDirection;
use smix_mcp::read_back::{self, ReadBack};
use smix_mcp::{SelectorParams, bounded, chain_of, point_of, timeout};

use crate::SmixMcpService;
use crate::tap_report;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct SwipeParams {
    /// Which way the finger moves: up, down, left, or right. "up" drags
    /// the content up, so what is below comes into view. Leave it out
    /// when giving swipe_from and swipe_to.
    direction: Option<String>,
    /// Where the finger starts, as "X%,Y%" or "X,Y" in 0..1. The
    /// authorised coordinate escape hatch for swipe, for screens with
    /// nothing nameable to swipe between. Needs swipe_to as well.
    swipe_from: Option<String>,
    /// Where the finger ends, same form as swipe_from.
    swipe_to: Option<String>,
}

/// Nested rather than flattened, to match `smix_fill` — the two tools that
/// take a selector plus something else should read the same way.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct ScrollParams {
    /// Which element to bring into view. Give exactly one of id / text /
    /// label / role / ocrText — prefer id.
    target: SelectorParams,
    /// Which way to look for the element: up, down, left, or right. Names
    /// what you want to see — "down" brings what is below into view — and
    /// the finger moves the other way. Defaults to "down".
    #[serde(default)]
    direction: Option<String>,
}

/// What to press, and for how long.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct LongPressParams {
    /// What to press: exactly one of id / text / label / role / ocrText,
    /// or point ("X%,Y%" or "X,Y" in 0..1) for a place with nothing
    /// nameable, such as an empty spot on a home screen.
    target: SelectorParams,
    /// How long the finger stays down, in milliseconds. Defaults to 500.
    #[serde(default)]
    duration_ms: Option<u64>,
}

/// Where a drag starts and ends, and its timing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct DragParams {
    /// Where the finger goes down, named like smix_tap's target, point
    /// included.
    from: SelectorParams,
    /// Where it lifts, same forms as from.
    to: SelectorParams,
    /// How long the finger stays still at the start before moving, in
    /// milliseconds (0..=10000, default 500). Long enough for a home
    /// screen icon or a launcher widget to come loose; on iOS a hold past
    /// about 700 ms opens the icon's menu first and the move then picks a
    /// menu item instead of carrying the icon.
    #[serde(default)]
    hold_ms: Option<u64>,
    /// How long the move takes, in milliseconds (50..=10000, default 800).
    #[serde(default)]
    duration_ms: Option<u64>,
    /// How long the finger rests at the end before lifting, in
    /// milliseconds (0..=5000, default 300), so a drop target such as
    /// "Remove" sees it.
    #[serde(default)]
    release_ms: Option<u64>,
}

#[tool_router(router = gesture_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Swipe once across the middle of the screen. `direction` is the way the finger moves: up drags the content up, so what is below comes into view (smix_scroll reads the same words the other way round). Or give swipe_from and swipe_to for a path of your own. An Apple TV has no touch screen and refuses a swipe by name: press an arrow with smix_press_key there. Always answers verified: false: a swipe names no target to read back. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix swipe
    async fn smix_swipe(
        &self,
        Parameters(params): Parameters<SwipeParams>,
    ) -> Result<CallToolResult, McpError> {
        let (from, to) = smix_mcp::swipe_path(
            params.direction.as_deref(),
            params.swipe_from.as_deref(),
            params.swipe_to.as_deref(),
        )
        .map_err(|why| McpError::invalid_params(why, None))?;
        let app = self.bound_app().await?;
        app.swipe_at_coord(from, to)
            .await
            .map_err(|e| McpError::internal_error(smix_mcp::swipe_refused(e, from, to), None))?;
        let said = format!(
            "swiped: ({:.3}, {:.3}) → ({:.3}, {:.3})",
            from.0, from.1, to.0, to.1
        );
        Ok(tap_report::acted(
            said,
            &ReadBack::unverified(read_back::SWIPE),
        ))
    }

    #[tool(
        description = timeout::SCROLL.describe("Swipe until an element is wholly in view, then stop. Use this rather than repeated swipes — it knows when to stop. Takes id / text / label / role / ocrText or a fallback chain of them: after each swipe it reads the tree, then each ocrText in the chain's order. timeoutMs: 0 looks once and sends no swipe. It succeeds only if the element is wholly in view. Answers verified: true: it stops only once it has read the element wholly in view, and fails otherwise. Needs smix_use, then the session smix_launch_app opens.")
    )]
    /// CLI: smix scroll
    async fn smix_scroll(
        &self,
        Parameters(params): Parameters<ScrollParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.target.to_selector()?;
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point is already a place on this screen; scrolling to it means nothing — the schema says so and now this does too. Name the \
                 element with id / text / label / role / ocrText, or tap the \
                 point and act on what the tap put on screen.",
                None,
            ));
        }
        // A chain and an `ocrText` are both looked for after every swipe:
        // the scroll loop reads the tree and then each `ocrText` in the
        // order the chain names them. A point inside a chain is still a
        // place rather than something a swipe can bring into view.
        if let Some(layers) = chain_of(&sel) {
            for (i, layer) in layers.iter().enumerate() {
                if point_of(layer).is_some() {
                    return Err(McpError::invalid_params(
                        format!(
                            "fallback[{i}] is a point, and a point is a place rather \
                             than something a scroll can bring into view. Only smix_tap takes one"
                        ),
                        None,
                    ));
                }
            }
        }
        let dir = parse_direction(params.direction.as_deref().unwrap_or("down"))?;
        let look = timeout::SCROLL.bound(params.target.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        bounded::scroll(&app, &sel, dir, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        // the scroll ends only on a look that found the target wholly in view
        Ok(tap_report::acted(
            format!("scrolled to: {}", smix_selector::describe_selector(&sel)),
            &ReadBack::verified(&sel),
        ))
    }

    #[tool(
        description = timeout::LONG_PRESS.describe("Press and hold an element or a point. For what opens on a long press: a context menu, a home screen's edit mode, a launcher widget's resize frame. Name the target like smix_tap, or give point for a place with nothing nameable. durationMs defaults to 500. The bound covers finding the element, including aiming again if it moved. A press that missed its element fails; one that went answers verified: false, because whether its landing could be compared is not handed back. Needs the session smix_launch_app opens.")
    )]
    /// CLI: smix long-press
    async fn smix_long_press(
        &self,
        Parameters(params): Parameters<LongPressParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.target.to_selector()?;
        if chain_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a long press is one touch in one place; name one element or point, not a fallback chain",
                None,
            ));
        }
        let look = timeout::LONG_PRESS.bound(params.target.timeout_ms, &sel)?;
        let ms = params.duration_ms.unwrap_or(500);
        let app = self.bound_app().await?;
        let pressed = bounded::long_press(&app, &sel, ms, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        let read = match pressed {
            bounded::Pressed::Point => ReadBack::unverified(read_back::NO_TARGET),
            bounded::Pressed::Element => ReadBack::unverified(read_back::LONG_PRESS),
        };
        let said = format!(
            "long-pressed {} for {ms} ms",
            smix_selector::describe_selector(&sel)
        );
        Ok(tap_report::acted(said, &read))
    }

    #[tool(
        description = timeout::DRAG.describe("Press, hold, move and lift as one touch: drag a home screen icon or widget, move a launcher widget to Remove, reorder a list. from and to are each named like smix_tap's target or a point. There is one bound for finding both ends. Give it on from or to, or give the same value on both. The finger holds still holdMs (default 500), moves for durationMs (default 800), rests releaseMs (default 300), then lifts. Always answers verified: false: where a drop lands is the app's to decide. Needs the session smix_launch_app opens.")
    )]
    /// CLI: smix drag
    async fn smix_drag(
        &self,
        Parameters(params): Parameters<DragParams>,
    ) -> Result<CallToolResult, McpError> {
        let from = params.from.to_selector()?;
        let to = params.to.to_selector()?;
        let look = timeout::DRAG
            .bound_of_two((params.from.timeout_ms, &from), (params.to.timeout_ms, &to))?;
        let timing = (
            params.hold_ms.unwrap_or(smix_input::DRAG_DEFAULT_HOLD_MS),
            params
                .duration_ms
                .unwrap_or(smix_input::DRAG_DEFAULT_DURATION_MS),
            params
                .release_ms
                .unwrap_or(smix_input::DRAG_DEFAULT_RELEASE_MS),
        );
        let app = self.bound_app().await?;
        let d = bounded::drag(&app, &from, &to, timing, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        let said = format!(
            "dragged ({:.3}, {:.3}) → ({:.3}, {:.3}): held {} ms, moved {} ms, rested {} ms",
            d.from.0, d.from.1, d.to.0, d.to.1, d.hold_ms, d.duration_ms, d.release_ms
        );
        Ok(tap_report::acted(
            said,
            &ReadBack::unverified(read_back::DRAG),
        ))
    }
}

fn parse_direction(s: &str) -> Result<SwipeDirection, McpError> {
    smix_mcp::direction_of(s).map_err(|why| McpError::invalid_params(why, None))
}

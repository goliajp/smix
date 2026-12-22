use crate::*;
use smix_mcp::{bounded, chain_look, timeout};

#[tool_router(router = read_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Get the raw A11yNode tree of the current screen. Needs smix_use, then smix_launch_app."
    )]
    /// CLI: smix tree
    async fn smix_tree(&self) -> Result<CallToolResult, McpError> {
        let app = self.bound_app().await?;
        let tree = app
            .tree()
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let json = serde_json::to_string_pretty(&tree).unwrap_or_default();
        Ok(CallToolResult::success(vec![ContentBlock::text(json)]))
    }

    #[tool(
        description = "Check whether an element is on screen, as a plain true/false. It looks once and takes no timeoutMs; a look at a screen that does not hold the app (Android, right after a launch) is made again for up to 3 s, then fails with SCREEN_NOT_READ. Use smix_assert_visible with timeoutMs to wait. An ocrText selector reads the screen with OCR: Apple Vision on iOS, ML Kit's Latin script on Android. Needs smix_use, then smix_launch_app."
    )]
    /// CLI: smix find
    async fn smix_find(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        timeout::FIND.refused(params.timeout_ms)?;
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point names a place, not an element, so there is nothing here to \
                 find. Only smix_tap takes one. Name the element with id / text / \
                 label / role / ocrText, or tap the point and check what the tap \
                 landed on.",
                None,
            ));
        }
        let app = self.bound_app().await?;
        if let Some(layers) = chain_of(&sel) {
            for (i, layer) in layers.iter().enumerate() {
                if point_of(layer).is_some() {
                    return Err(McpError::invalid_params(
                        format!(
                            "fallback[{i}] is a point, and a point is a place rather \
                             than something that can be seen. Only smix_tap takes one"
                        ),
                        None,
                    ));
                }
            }
            let hit = smix_mcp::chain_look::visible_now(&app, &sel, &layers)
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
            return Ok(CallToolResult::success(vec![ContentBlock::text(
                match hit {
                    Some(i) => format!(
                        "true — fallback[{i}] {}",
                        smix_selector::describe_selector(&layers[i])
                    ),
                    None => format!("false — all {} fallback layers missed", layers.len()),
                },
            )]));
        }
        // an ocrText selector is read off the pixels, as a chain's layer is
        let exists = smix_mcp::chain_look::visible_now(&app, &sel, std::slice::from_ref(&sel))
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?
            .is_some();
        Ok(CallToolResult::success(vec![ContentBlock::text(
            if exists { "true" } else { "false" }.to_string(),
        )]))
    }

    #[tool(
        description = timeout::ASSERT_VISIBLE.describe("Assert an element is on screen, returning as soon as it appears. Fails with the visible elements and near-miss suggestions for a tree selector. An ocrText selector reads the screen with OCR: Apple Vision on iOS, ML Kit's Latin script on Android. Needs smix_use, then smix_launch_app.")
    )]
    /// CLI: smix wait-for
    async fn smix_assert_visible(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point names a place, not an element, so there is nothing here to \
                 assert. Only smix_tap takes one. Name the element with id / text / \
                 label / role / ocrText, or tap the point and check what the tap \
                 landed on.",
                None,
            ));
        }
        let look = timeout::ASSERT_VISIBLE.bound(params.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        refuse_point_layers(&sel)?;
        if let Some(seen) = bounded::assert_visible(&app, &sel, look)
            .await
            .map_err(bounded::Failed::into_error)?
        {
            let said = format!("visible: {}", seen.hit.said());
            return Ok(chain_look::seen(
                said,
                &smix_driver::chain::Ended::Hit(seen.hit),
                smix_sdk::target_looked::fields(look.bound(), seen.spent),
            ));
        }
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "visible: {}",
            smix_selector::describe_selector(&sel)
        ))]))
    }

    #[tool(
        description = timeout::ASSERT_NOT_VISIBLE.describe("Assert an element leaves the screen. If it is already absent, the first look succeeds. An ocrText selector reads the screen with OCR: Apple Vision on iOS, ML Kit's Latin script on Android. Needs smix_use, then smix_launch_app.")
    )]
    /// CLI: smix wait-for <SELECTOR> --absent
    async fn smix_assert_not_visible(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point names a place, not an element, so there is nothing here to \
                 assert the absence of. Only smix_tap takes one. Name the element with id / text / \
                 label / role / ocrText, or tap the point and check what the tap \
                 landed on.",
                None,
            ));
        }
        let look = timeout::ASSERT_NOT_VISIBLE.bound(params.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        refuse_point_layers(&sel)?;
        bounded::assert_not_visible(&app, &sel, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        let said = match chain_of(&sel) {
            Some(layers) => format!("not visible: all {} fallback layers", layers.len()),
            None => format!("not visible: {}", smix_selector::describe_selector(&sel)),
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(said)]))
    }
}

fn refuse_point_layers(sel: &smix_sdk::Selector) -> Result<(), McpError> {
    if let Some(layers) = chain_of(sel)
        && let Some(i) = layers.iter().position(|layer| point_of(layer).is_some())
    {
        return Err(McpError::invalid_params(
            format!(
                "fallback[{i}] is a point, and a point is a place rather                  than something that can be seen. Only smix_tap takes one"
            ),
            None,
        ));
    }
    Ok(())
}

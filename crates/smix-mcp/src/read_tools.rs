use crate::*;

// the description states the bound in whole seconds
const _: () = assert!(smix_sdk::TargetLook::USUAL_MS.is_multiple_of(1000));

fn assert_visible_description() -> String {
    let secs = smix_sdk::TargetLook::USUAL_MS / 1000;
    format!(
        "Assert an element is on screen, waiting up to {secs}s. Fails with the visible elements and near-miss suggestions when it is not — paste that failure back to yourself to see what the screen actually had. An ocrText selector polls Apple Vision OCR on the same {secs}s budget. Needs smix_use, then the session smix_launch_app opens."
    )
}

#[tool_router(router = read_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Get the raw A11yNode tree of the current screen. Needs smix_use, then the session smix_launch_app opens."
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
        description = "Check whether an element is on screen, as a plain true/false. Use this to look before you act; use smix_assert_visible when absence should be a failure. An ocrText selector runs an Apple Vision OCR pass. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix find
    async fn smix_find(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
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
            let hit = smix_mcp::chain_look::first_visible_layer(&app, &layers)
                .await
                .map_err(|e| McpError::internal_error(e.failure.to_prompt(), None))?;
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
        // The tree resolver never matches OcrText (live-vision op, not a
        // tree predicate) — routed through `app.find` an ocrText selector
        // is always false. Dispatch it to the OCR path instead, as the
        // maestro adapter does.
        let exists = match ocr_text_of(&sel) {
            Some(needle) => app
                .find_by_text_ocr(needle, ocr_locales_of(&sel))
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?
                .is_some(),
            None => app
                .find(&sel)
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?,
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(
            if exists { "true" } else { "false" }.to_string(),
        )]))
    }

    #[tool(
        description = assert_visible_description()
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
            let bound = smix_driver::chain::usual();
            let seen = smix_mcp::bounded::see_chain(&app, &layers, bound)
                .await
                .map_err(|failed| failed.into_error())?;
            let said = format!("visible: {}", seen.hit.said());
            return Ok(smix_mcp::chain_look::seen(
                said,
                &smix_driver::chain::Ended::Hit(seen.hit),
                smix_sdk::target_looked::fields(bound, seen.spent),
            ));
        }
        match ocr_text_of(&sel) {
            // Same budget and cadence as the tree path: `App::assert_visible`
            // waits the usual bound at the driver's 250 ms poll interval.
            Some(needle) => {
                let timeout = smix_sdk::TargetLook::usual();
                let start = std::time::Instant::now();
                loop {
                    // judged by when this look began: one OCR pass takes seconds
                    let began = std::time::Instant::now();
                    let hit = app
                        .find_by_text_ocr(needle, ocr_locales_of(&sel))
                        .await
                        .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
                    if hit.is_some() {
                        break;
                    }
                    if began.duration_since(start) >= timeout {
                        return Err(McpError::internal_error(
                            format!(
                                "expect.toBeVisible: not visible — {} (Apple Vision OCR \
                                 found no match within {}ms; check spelling / recognition \
                                 language / surface contrast)",
                                smix_selector::describe_selector(&sel),
                                timeout.as_millis()
                            ),
                            None,
                        ));
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
            None => {
                app.assert_visible(&sel, smix_sdk::TargetLook::usual())
                    .await
                    .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
            }
        }
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "visible: {}",
            smix_selector::describe_selector(&sel)
        ))]))
    }

    #[tool(
        description = "Assert an element is NOT on screen (single probe, no waiting). An ocrText selector checks with one Apple Vision OCR pass. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix wait-for --absent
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
            let hit = smix_mcp::chain_look::first_visible_layer(&app, &layers)
                .await
                .map_err(|e| McpError::internal_error(e.failure.to_prompt(), None))?;
            return Ok(CallToolResult::success(vec![ContentBlock::text(
                match hit {
                    Some(i) => {
                        return Err(McpError::internal_error(
                            format!(
                                "fallback[{i}] {} is visible",
                                smix_selector::describe_selector(&layers[i])
                            ),
                            None,
                        ));
                    }
                    None => format!("not visible: all {} fallback layers", layers.len()),
                },
            )]));
        }
        match ocr_text_of(&sel) {
            // A tree-routed OcrText never matches, so this assert used to
            // pass vacuously — a false green. Probe OCR once, mirroring the
            // tree path's single non-waiting `find`.
            Some(needle) => {
                let hit = app
                    .find_by_text_ocr(needle, ocr_locales_of(&sel))
                    .await
                    .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
                if hit.is_some() {
                    return Err(McpError::internal_error(
                        format!(
                            "expect.toNotBeVisible: element is visible — {}",
                            smix_selector::describe_selector(&sel)
                        ),
                        None,
                    ));
                }
            }
            None => {
                app.assert_not_visible(&sel, Duration::ZERO)
                    .await
                    .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
            }
        }
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "not visible: {}",
            smix_selector::describe_selector(&sel)
        ))]))
    }
}

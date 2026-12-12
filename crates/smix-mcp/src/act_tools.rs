use crate::*;
use smix_mcp::read_again;
use smix_mcp::read_back::{self, FieldRead, ReadBack};

#[tool_router(router = act_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Tap an element. Name it with exactly one of id / text / label / role / ocrText — prefer id, which survives copy changes and localization. An ocrText selector OCRs the screen and taps the matched text's center. Answers verified: true when the touch was checked to land on the element, also for the layer of a fallback chain that answered; verified: false with the reason for a point or an ocrText hit, or when the hit check could not compare the touch with the element. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix tap
    async fn smix_tap(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        let app = self.bound_app().await?;
        // OcrText bypasses the tree resolver: find the text's frame via
        // Apple Vision OCR and tap its normalized center (IOHID
        // synthesize), the same dispatch the maestro adapter uses.
        // A chain is tried a layer at a time, first hit wins — the shape
        // `fallback:` has in a flow. Handing the whole chain to the
        // resolver is one no instead of several tries.
        if let Some(layers) = chain_of(&sel) {
            let failed =
                |e: smix_sdk::ExpectationFailure| McpError::internal_error(e.to_prompt(), None);
            for (i, layer) in layers.iter().enumerate() {
                // a layer the tree resolves has its landing checked like any
                // other tap; a point or an OCR hit has nothing to compare
                let read = match (point_of(layer), ocr_text_of(layer)) {
                    (Some((nx, ny)), _) => {
                        app.tap_at_coord(nx, ny).await.map_err(failed)?;
                        Some(ReadBack::unverified(read_back::NO_TARGET))
                    }
                    (_, Some(needle)) => {
                        let found = app.find_by_text_ocr(needle, ocr_locales_of(layer)).await;
                        match found.map_err(failed)? {
                            Some(f) => {
                                app.tap_at_coord(f.mid_x(), f.mid_y())
                                    .await
                                    .map_err(failed)?;
                                Some(ReadBack::unverified(read_back::NO_TARGET))
                            }
                            None => None,
                        }
                    }
                    _ if app.find(layer).await.map_err(failed)? => {
                        let outcome = app
                            .tap(layer, smix_sdk::TargetLook::usual())
                            .await
                            .map_err(failed)?;
                        Some(ReadBack::of_touch(&outcome.verdict))
                    }
                    _ => None,
                };
                if let Some(read) = read {
                    let said = format!(
                        "tapped: fallback[{i}] {}",
                        smix_selector::describe_selector(layer)
                    );
                    return Ok(tap_report::acted(said, &read));
                }
            }
            return Err(McpError::internal_error(
                format!("all {} fallback layers missed", layers.len()),
                None,
            ));
        }
        let mut screen = None;
        let outcome = match (point_of(&sel), ocr_text_of(&sel)) {
            // A place, not a thing: the resolver has nothing to match, so
            // the touch is synthesised straight at the coordinate — the
            // same dispatch `tapOn: { point: … }` takes in a flow.
            (Some((nx, ny)), _) => app.tap_at_coord(nx, ny).await.map(|at| {
                screen = Some(at);
                smix_sdk::ActOutcome::unjudged()
            }),
            // An OCR hit is a text frame, not a resolved element, so
            // there is nothing to have missed.
            (_, Some(needle)) => app
                .tap_by_text_ocr(needle, ocr_locales_of(&sel))
                .await
                .map(|()| smix_sdk::ActOutcome::unjudged()),
            _ => app.tap(&sel, smix_sdk::TargetLook::usual()).await,
        }
        .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let report = tap_report::tapped(&sel, &outcome, screen);
        Ok(tap_report::acted(
            report,
            &ReadBack::of_touch(&outcome.verdict),
        ))
    }

    #[tool(
        description = "Type text into a field, replacing what it holds. Names the field like smix_tap, except ocrText — an OCR hit is a text frame, not a focusable element. Tap the field first if it is not already focused. Filling the same field twice leaves the second value, not both. Reads the field's value afterwards, for up to 3 s while it shows other text: verified: true when it is the text typed, verified: false with the reason otherwise (a secure field shows its value masked); the text itself is never repeated. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix fill
    async fn smix_fill(
        &self,
        Parameters(params): Parameters<FillParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.target.to_selector()?;
        if chain_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "typing needs one field, and a chain is several ways to name one thing. Find it with smix_find first, then fill what you found",
                None,
            ));
        }
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point names a place, not a field with a value — the schema says so and now this does too. Name the \
                 element with id / text / label / role / ocrText, or tap the \
                 point and act on what the tap put on screen.",
                None,
            ));
        }
        if ocr_text_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "ocrText cannot name a fill target — an OCR hit is a text frame on \
                 the screen, not a focusable accessibility element, so there is \
                 nothing to type into. Name the field with id / text / label / role; \
                 if the field is invisible to the accessibility tree, smix_tap it via \
                 ocrText to focus it, then smix_fill the field the tree does expose",
                None,
            ));
        }
        let app = self.bound_app().await?;
        app.fill(&sel, &params.text)
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let field = || async {
            match app.find_one(&sel).await {
                Ok(Some(field)) => Ok(FieldRead {
                    value: field.value,
                    placeholder: field.placeholder_value,
                }),
                Ok(None) => Err("no element answers to that selector any more".to_string()),
                Err(e) => Err(e.message),
            }
        };
        let read = read_again::after_a_fill(&params.text, field).await;
        // The value never comes back out — see `cmd_fill` in smix-cli
        // for why the length is the whole confirmation. This surface is
        // the more exposed of the two: an MCP result is written into the
        // conversation by construction.
        let said = format!(
            "filled {} ({} chars)",
            smix_selector::describe_selector(&sel),
            params.text.chars().count()
        );
        Ok(tap_report::acted(
            said,
            &ReadBack::of_fill(&params.text, read),
        ))
    }

    #[tool(
        description = "Launch an app by bundle id, or bring it to the front if it is running. Opens the runner session the other tools drive through — call this before smix_describe / smix_tap / etc. Answers verified: true when the simulator lists the app among its running apps afterwards. Needs a device bound with smix_use."
    )]
    /// CLI: smix sim launch
    async fn smix_launch_app(
        &self,
        Parameters(params): Parameters<BundleParams>,
    ) -> Result<CallToolResult, McpError> {
        let mut app = self.bound_app_mut().await?;
        app.launch(&params.bundle_id)
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        // iOS driving requires a live runner session (v2 break #1). Bind
        // one to the launched bundle so the sense/act tools below drive
        // through it instead of the removed legacy per-request path.
        app.open_session_in_place(&params.bundle_id, true)
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let read = running(app.udid(), &params.bundle_id).await;
        Ok(tap_report::acted(
            format!("launched: {}", params.bundle_id),
            &ReadBack::of_app(&params.bundle_id, true, read),
        ))
    }

    #[tool(
        description = "Terminate an app by bundle id. Already-stopped is a no-op success. Answers verified: true when the simulator no longer lists the app among its running apps; the list is read for up to 3 s after the stop, and an app still listed then answers verified: false. Needs a device bound with smix_use."
    )]
    /// CLI: smix sim terminate
    async fn smix_stop_app(
        &self,
        Parameters(params): Parameters<BundleParams>,
    ) -> Result<CallToolResult, McpError> {
        let app = self.bound_app().await?;
        if app.udid().is_none() {
            return Err(missing_udid_error());
        }
        // an app that was not running comes back Ok; an error is a stop that did not happen
        app.terminate(&params.bundle_id)
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let read = read_again::after_a_stop(|| running(app.udid(), &params.bundle_id)).await;
        Ok(tap_report::acted(
            format!("stopped: {}", params.bundle_id),
            &ReadBack::of_app(&params.bundle_id, false, read),
        ))
    }

    #[tool(
        description = "Press a named key (return, delete, back, home, volume up, tab, escape, the arrows, maestro's spellings) or a combination (shift+tab, cmd+a). On an iPhone or iPad simulator the key goes where the device's keyboard state says: with a hardware keyboard set on through `smix sim settings --device <udid> hardware-keyboard=on` and reported connected, every key and combination is a hardware key; without that setting, whatever the device reports, return, space and delete are the software keyboard's, and tab, escape, the arrows and combinations are refused naming that setting. A key press never connects a keyboard. Answers verified: true when the focused element read after the key is another one than before; verified: false with the reason when focus stayed, and for a device button. Needs smix_use, then the session smix_launch_app opens."
    )]
    /// CLI: smix press-key
    async fn smix_press_key(
        &self,
        Parameters(params): Parameters<PressKeyParams>,
    ) -> Result<CallToolResult, McpError> {
        let asked: KeyAsked = params
            .key
            .parse()
            .map_err(|e: String| McpError::invalid_params(e, None))?;
        let app = self.bound_app().await?;
        let pressed = app
            .press_key_saying(&asked, params.key.trim())
            .await
            .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        let sent = pressed.as_ref().map_or(String::new(), |p| {
            format!(" (sent as: {})", p.sent_as.as_str())
        });
        Ok(tap_report::acted(
            format!("pressed: {}{sent}", params.key),
            &ReadBack::of_key(pressed.as_ref()),
        ))
    }
}

/// Whether the simulator lists `bundle` among its running apps, read from
/// its launchd through simctl.
async fn running(udid: Option<&str>, bundle: &str) -> Result<bool, String> {
    let udid = udid.ok_or("no simulator UDID is bound to ask")?;
    smix_simctl::SimctlClient::new()
        .app_is_running(udid, bundle)
        .await
        .map_err(|e| e.to_string())
}

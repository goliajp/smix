//! A tap on a selector of any form, and whether a selector is on screen.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// One-shot visibility probe. Returns Ok(true) if the
    /// selector matches on the current screen (via tree or OCR). Used
    /// by tapOn poll + scrollUntilVisible poll. Uses `App::find` for
    /// tree-based subs and `App::find_by_text_ocr` for OcrText subs.
    pub(crate) async fn check_selector_visible(
        &mut self,
        sel: &Selector,
    ) -> Result<bool, RunError> {
        // A locale map reaching the resolver matches nothing, and this
        // probe answers a gate: `when.notVisible` would fire because
        // the question was never asked, which is a wrong branch taken
        // in silence rather than an error anyone sees.
        let sel = &self.with_session_locale(&self.desugar_localized_text(sel));
        match sel {
            Selector::OcrText {
                ocr_text, locales, ..
            } => text_was_seen(self.app.find_by_text_ocr(ocr_text, locales).await),
            Selector::Fallback { fallback } => {
                // Tree-based subs first (cheap), then OCR subs.
                for sub in fallback.iter() {
                    if matches!(sub, Selector::OcrText { .. }) {
                        continue;
                    }
                    if was_seen(self.app.find(sub).await)? {
                        return Ok(true);
                    }
                }
                for sub in fallback.iter() {
                    if let Selector::OcrText {
                        ocr_text, locales, ..
                    } = sub
                    {
                        let eff_locales: Vec<String> = if locales.is_empty() {
                            vec![self.last_locale.clone()]
                        } else {
                            locales.clone()
                        };
                        if text_was_seen(self.app.find_by_text_ocr(ocr_text, &eff_locales).await)? {
                            return Ok(true);
                        }
                    }
                }
                Ok(false)
            }
            _ => was_seen(self.app.find(sel).await),
        }
    }

    pub(crate) async fn run_tap(
        &mut self,
        selector: &Selector,
        optional: bool,
    ) -> Result<RunStepReport, RunError> {
        // Fallback chain: try each sub-selector in order and tap the
        // first hit. Misses record a per-layer trace for an
        // AI-readable suggestion; an all-miss raises ElementNotFound
        // carrying that chain trace as a hint.
        //
        // A chain with an `OcrText` layer goes round again within
        // `SMIX_TAP_OCR_POLL_MS` (default 3000): OCR reads a frame and can
        // read one taken before the text arrived. Without one, one pass.
        if let Selector::Fallback { fallback } = selector {
            return self.run_tap_fallback(selector, fallback, optional).await;
        }
        // Point is the last-resort direct coord form: dispatch
        // straight to tap_at_coord (IOHID synthesize, same as
        // Step::TapAtPoint).
        if let Selector::Point { nx, ny } = selector {
            self.app.tap_at_coord(*nx, *ny).await?;
            return Ok(RunStepReport::Ok);
        }
        // AnchorRelative bypasses the resolver: the target has no a11y
        // form of its own, only the anchor does, so the touch goes to the
        // anchor's centre plus (dx, dy) — refused when that is off screen.
        if let Selector::AnchorRelative { anchor, .. } = selector {
            let target = crate::drag::Through(self.app);
            return match smix_driver::locate_for(&target, selector, Duration::ZERO).await {
                Ok((nx, ny)) => {
                    self.app.tap_at_coord(nx, ny).await?;
                    Ok(RunStepReport::Ok)
                }
                Err(e) if e.code != FailureCode::ElementNotFound => Err(RunError::Sdk(e)),
                Err(_) => {
                    if optional {
                        Ok(RunStepReport::Skipped {
                            reason: format!(
                                "optional tapOn anchored: anchor not found ({})",
                                smix_sdk::describe_selector(anchor)
                            ),
                        })
                    } else {
                        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::ElementNotFound),
                            message: format!(
                                "tapOn anchored: anchor not found ({})",
                                smix_sdk::describe_selector(anchor)
                            ),
                            selector: Some(selector.clone()),
                            hint: Some(
                                "anchored coord requires the anchor sub-selector to \
                                 resolve to exactly one node; check anchor selector"
                                    .into(),
                            ),
                            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                        })))
                    }
                }
            };
        }
        // OcrText dispatches straight through App::find_by_text_ocr →
        // tap_at_norm_coord (IOHID synthesize, same as the
        // /tap-at-norm-coord path). It bypasses the resolver and is
        // NOT desugared into Selector::Text, because an element OCR
        // can see may not exist in the a11y tree at all. Empty
        // `locales` falls back to the adapter's last_locale.
        if let Selector::OcrText {
            ocr_text, locales, ..
        } = selector
        {
            let effective_locales: Vec<String> = if locales.is_empty() {
                vec![self.last_locale.clone()]
            } else {
                locales.clone()
            };
            return match self
                .app
                .find_by_text_ocr(ocr_text, &effective_locales)
                .await?
            {
                Some(frame) => {
                    self.app.tap_at_coord(frame.mid_x(), frame.mid_y()).await?;
                    Ok(RunStepReport::Ok)
                }
                None => {
                    if optional {
                        Ok(RunStepReport::Skipped {
                            reason: format!(
                                "optional tapOn ocrText: OCR found no match for \"{ocr_text}\" (locales={effective_locales:?})"
                            ),
                        })
                    } else {
                        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::ElementNotFound),
                            message: format!(
                                "tapOn ocrText: OCR found no match for \"{ocr_text}\""
                            ),
                            selector: Some(selector.clone()),
                            hint: Some(
                                "Apple Vision OCR returned 0 matching observations; check \
                                 spelling / recognition language / surface contrast"
                                    .into(),
                            ),
                            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                        })))
                    }
                }
            };
        }
        // Desugar LocalizedText → Text by last_locale before all
        // routing below.
        let desugared = self.desugar_localized_text(selector);
        let selector: &Selector = &desugared;
        // SwiftUI modal dismiss ids route via App::tap_xcui (swift
        // /tap-by-id → XCUIElement-anchored coord.tap) to match the
        // SDK self-path. This branch exists for capability parity —
        // the adapter must not quietly downgrade an SDK capability —
        // and does NOT address the underlying iOS 17+ behavior where a
        // SwiftUI .sheet / .alert / .confirmationDialog /
        // .fullScreenCover binding doesn't fire from
        // XCUIElement.tap(). Only Id-form selectors with default
        // modifiers route through tap_xcui; Text/Label/Role and
        // Id-with-modifiers selectors keep the default tap path.
        if let Selector::Id { id, modifiers } = selector
            && modifiers == &smix_sdk::Modifiers::default()
            && is_swiftui_modal_dismiss_id(id)
        {
            return match self.app.tap_xcui(id).await {
                Ok(()) => Ok(RunStepReport::Ok),
                Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                    Ok(RunStepReport::Skipped {
                        reason: format!(
                            "optional tapOn (modal-dismiss tap_xcui): element not found ({}); skipped",
                            smix_sdk::describe_selector(selector)
                        ),
                    })
                }
                Err(e) => Err(RunError::Sdk(e)),
            };
        }
        // Auto-scroll on tab tap: SwiftUI tab-bar ids (`v2-tab-*`)
        // route via App::tap_xcui so the tap survives a fixture where
        // the bar wraps into a ScrollView. maestro CLI's `tapOn id:`
        // is static, so this routing keeps the adapter ahead of
        // maestro on the tab-navigation path. Deliberately scoped to
        // the SwiftUI tab namespace: tap_xcui does not fire onPress on
        // an RN Pressable, and RN is not in the fixture id space, so
        // widening this branch would risk that regression.
        if let Selector::Id { id, modifiers } = selector
            && modifiers == &smix_sdk::Modifiers::default()
            && is_swiftui_navigation_or_tab_id(id)
        {
            return match self.app.tap_xcui(id).await {
                Ok(()) => Ok(RunStepReport::Ok),
                Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                    Ok(RunStepReport::Skipped {
                        reason: format!(
                            "optional tapOn (nav-tab tap_xcui): element not found ({}); skipped",
                            smix_sdk::describe_selector(selector)
                        ),
                    })
                }
                Err(e) => Err(RunError::Sdk(e)),
            };
        }
        let result = self.app.tap(selector, TargetLook::usual()).await;
        match result {
            Ok(()) => Ok(RunStepReport::Ok),
            Err(e) if optional && e.code == FailureCode::ElementNotFound => {
                Ok(RunStepReport::Skipped {
                    reason: format!(
                        "optional tapOn: element not found ({}); skipped",
                        smix_sdk::describe_selector(selector)
                    ),
                })
            }
            Err(e) => Err(RunError::Sdk(e)),
        }
    }

    pub(crate) async fn run_tap_fallback(
        &mut self,
        selector: &Selector,
        fallback: &[Selector],
        optional: bool,
    ) -> Result<RunStepReport, RunError> {
        fn contains_ocr(sel: &Selector) -> bool {
            match sel {
                Selector::OcrText { .. } => true,
                Selector::Fallback { fallback } => fallback.iter().any(contains_ocr),
                _ => false,
            }
        }
        let has_ocr = fallback.iter().any(contains_ocr);
        let poll_budget: Duration = if has_ocr {
            Duration::from_millis(
                std::env::var("SMIX_TAP_OCR_POLL_MS")
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(3000),
            )
        } else {
            // No OCR anywhere: budget = 0 ⇒ single pass.
            Duration::from_millis(0)
        };
        use tokio::time::sleep;
        const POLL: Duration = Duration::from_millis(250);
        let budget = smix_driver::poll::Budget::new(poll_budget);
        let mut trace: Vec<String> = Vec::with_capacity(fallback.len());
        let (began, mut passes) = (std::time::Instant::now(), 0u32);
        loop {
            passes += 1;
            let look = budget.look();
            trace.clear();
            for (i, sub) in fallback.iter().enumerate() {
                let layer = format!("L{}", i + 1);
                // Recursively dispatch sub-selector through run_tap. Each
                // sub-selector handles its own miss; we treat
                // ElementNotFound as "this layer missed, try next" but
                // propagate other errors immediately.
                let sub_result = Box::pin(self.run_tap(sub, true /* optional */)).await;
                match sub_result {
                    Ok(RunStepReport::Ok) => {
                        return Ok(RunStepReport::Ok);
                    }
                    Ok(RunStepReport::Skipped { reason }) => {
                        trace.push(format!(
                            "{layer} {} MISS: {}",
                            smix_sdk::describe_selector(sub),
                            fallback_report::layer_miss(&reason)
                        ));
                    }
                    Err(e) => return Err(e),
                    _ => {
                        trace.push(format!(
                            "{layer} {} unexpected report",
                            smix_sdk::describe_selector(sub)
                        ));
                    }
                }
            }
            if budget.spent_by(look) {
                break;
            }
            sleep(POLL).await;
        }
        if optional {
            return Ok(RunStepReport::Skipped {
                reason: format!(
                    "optional tapOn fallback chain: all {} layers missed in {}; trace=[{}]",
                    fallback.len(),
                    fallback_report::chain_took(began, passes),
                    trace.join("; ")
                ),
            });
        }
        Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!(
                "tapOn fallback chain: all {} layers missed in {}",
                fallback.len(),
                fallback_report::chain_took(began, passes)
            ),
            selector: Some(selector.clone()),
            hint: Some(format!(
                "Per-layer trace (AI-readable): [{}]. \
                 Suggested fixes: 1) push upstream lib to set \
                 accessibilityIdentifier (L1 hit, fastest+stable); \
                 2) if multi-locale, add localized_text table (L4); \
                 3) if visible text varies, use ocrText (L5). \
                 Avoid L7 absolute coord as default. \
                 v1.0.23 poll budget (SMIX_TAP_OCR_POLL_MS, default 3000 ms) \
                 activates automatically when Fallback contains OCR — bump it \
                 if your post-transition mount is slower than 3 s.",
                trace.join("; ")
            )),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        })))
    }
}

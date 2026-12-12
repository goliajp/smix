//! Taps and gestures, and the point a touch goes to when the tree cannot say.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// One end of a drag: a point as it is, an `ocrText` or an anchor plus
    /// a shift as the point it reads to, an element as its centre.
    pub(crate) async fn drag_end(
        &mut self,
        sel: &Selector,
        end: &str,
    ) -> Result<(f64, f64), RunError> {
        let sel = self.desugar_localized_text(sel).into_owned();
        if let Some(at) = self
            .point_for_unreadable(&sel, smix_driver::TargetLook::usual())
            .await?
        {
            return Ok(at);
        }
        Ok(
            crate::drag::element_centre(self.app, &sel, end, smix_driver::TargetLook::usual())
                .await?,
        )
    }

    /// Where on screen a selector the tree cannot read points to, waited
    /// for: a point as it is, `ocrText:` the middle of the words it
    /// recognises, an anchor plus a shift the anchor moved by it. `None`
    /// at once for every other selector, which the caller resolves in the
    /// tree: there is nothing here to wait for, and waiting the whole
    /// budget first held a long press by id 5 s before it began to look.
    /// `None` after the budget: the form was read and nothing was there.
    pub(crate) async fn point_for_unreadable(
        &mut self,
        sel: &Selector,
        budget: Duration,
    ) -> Result<Option<(f64, f64)>, RunError> {
        if !names_a_point_off_the_tree(sel) {
            return Ok(None);
        }
        let budget = smix_driver::poll::Budget::new(budget);
        loop {
            let look = budget.look();
            if let Some(point) = self.point_for_unreadable_once(sel).await? {
                return Ok(Some(point));
            }
            if budget.spent_by(look) {
                return Ok(None);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// One look. The polling wrapper above is what the verbs use:
    /// every tree-based verb has an implicit wait, and an OCR branch
    /// that snapshots once would make the same step flakier for having
    /// been given a form it can read — measured, `assertVisible` with
    /// `ocrText:` missed text that `extendedWaitUntil` found on the
    /// same screen because one polled and the other did not.
    pub(crate) async fn point_for_unreadable_once(
        &mut self,
        sel: &Selector,
    ) -> Result<Option<(f64, f64)>, RunError> {
        match sel {
            Selector::Point { nx, ny } => Ok(Some((*nx, *ny))),
            Selector::OcrText {
                ocr_text, locales, ..
            } => {
                let eff: Vec<String> = if locales.is_empty() {
                    vec![self.last_locale.clone()]
                } else {
                    locales.clone()
                };
                Ok(self
                    .app
                    .find_by_text_ocr(ocr_text, &eff)
                    .await?
                    .map(|frame| (frame.mid_x(), frame.mid_y())))
            }
            Selector::AnchorRelative { anchor, dx, dy } => self
                .app
                .find_norm_coord(anchor)
                .await?
                .map(|at| crate::anchored::point(at, *dx, *dy, sel))
                .transpose(),
            _ => Ok(None),
        }
    }

    pub(crate) async fn run_tap_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::TapOn(crate::TapOnArgs {
                selector,
                optional,
                dispatch,
            }) => {
                // Explicit dispatch override. Which taps need which
                // mechanism is runtime knowledge (SwiftUI modal
                // binding vs RN Pressable) that belongs to the test
                // author — see `TapDispatch` docs.
                match dispatch {
                    Some(crate::TapDispatch::Xcui) => {
                        let desugared = self.desugar_localized_text(selector);
                        let Selector::Id { id, .. } = desugared.as_ref() else {
                            return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                                code: Some(FailureCode::DriverError),
                                message: "tapOn dispatch: xcui requires an `id:` selector".into(),
                                selector: Some(selector.clone()),
                                hint: Some(
                                    "XCUIElement-anchored dispatch resolves by \
                                     accessibilityIdentifier; give the target an id or \
                                     drop `dispatch: xcui` to use default routing"
                                        .into(),
                                ),
                                ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                            })));
                        };
                        // Waited for as the default tap waits: a sheet still
                        // sliding away keeps the element out of the query for
                        // a moment, and the first look failing in 64 ms is not
                        // an element that is not there.
                        let budget =
                            smix_driver::poll::Budget::new(smix_driver::TargetLook::usual());
                        let tapped = loop {
                            let look = budget.look();
                            // Not while something covers it: a sheet still
                            // going away, or a new one coming. The default
                            // tap waits for that; this one tapped through a
                            // transition, answered ok, and the app saw nothing.
                            if !self.ready_to_touch(desugared.as_ref()).await
                                && !budget.spent_by(look)
                            {
                                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                                continue;
                            }
                            match self.app.tap_xcui(id).await {
                                Err(e)
                                    if e.code == FailureCode::ElementNotFound
                                        && !budget.spent_by(look) =>
                                {
                                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                                }
                                other => break other,
                            }
                        };
                        match tapped {
                            Ok(()) => Ok(RunStepReport::Ok),
                            Err(e) if *optional && e.code == FailureCode::ElementNotFound => {
                                Ok(RunStepReport::Skipped {
                                    reason: format!(
                                        "optional tapOn (dispatch: xcui): element not found (id={id}); skipped"
                                    ),
                                })
                            }
                            Err(e) => Err(RunError::Sdk(e)),
                        }
                    }
                    Some(crate::TapDispatch::DaemonProxy) => {
                        let desugared = self.desugar_localized_text(selector);
                        match self
                            .app
                            .tap_with_mode(&desugared, smix_sdk::TapMode::DaemonProxySynthesize)
                            .await
                        {
                            Ok(()) => Ok(RunStepReport::Ok),
                            Err(e) if *optional && e.code == FailureCode::ElementNotFound => {
                                Ok(RunStepReport::Skipped {
                                    reason: format!(
                                        "optional tapOn (dispatch: daemonProxy): element not found ({}); skipped",
                                        smix_sdk::describe_selector(selector)
                                    ),
                                })
                            }
                            Err(e) => Err(RunError::Sdk(e)),
                        }
                    }
                    None => {
                        let tapped = self.run_tap(selector, *optional).await;
                        let named = self.desugar_localized_text(selector);
                        crate::popup_tap::or_a_popup_button(self.app, &named, tapped, warnings)
                            .await
                    }
                }
            }
            Step::TapAtPoint(crate::TapAtPointArgs { nx, ny }) => {
                let at = self.app.tap_at_coord(*nx, *ny).await?;
                warnings.extend(at.caveat().map(|c| format!("tapOn point: {c}")));
                Ok(RunStepReport::Ok)
            }
            Step::DoubleTapOn(crate::DoubleTapOnArgs { selector }) => {
                let desugared = self.desugar_localized_text(selector);
                if let Some((nx, ny)) = self
                    .point_for_unreadable(&desugared, smix_driver::TargetLook::usual())
                    .await?
                {
                    self.app.double_tap_at_coord(nx, ny).await?;
                } else {
                    self.app.double_tap(&desugared).await?;
                }
                Ok(RunStepReport::Ok)
            }
            Step::RepeatTap(crate::RepeatTapArgs {
                selector,
                times,
                interval_ms,
                hold_ms,
            }) => {
                self.app
                    .tap_burst(
                        &self.desugar_localized_text(selector),
                        *times,
                        *interval_ms,
                        *hold_ms,
                    )
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::LongPressOn(crate::LongPressOnArgs {
                selector,
                duration_ms,
                capture_during,
            }) => {
                let duration = Duration::from_millis(*duration_ms);
                if !*capture_during {
                    let desugared = self.desugar_localized_text(selector);
                    if let Some((nx, ny)) = self
                        .point_for_unreadable(&desugared, smix_driver::TargetLook::usual())
                        .await?
                    {
                        self.app
                            .long_press_at_coord(nx, ny, duration.as_millis() as u64)
                            .await?;
                    } else {
                        self.app.long_press(&desugared, duration).await?;
                    }
                    return Ok(RunStepReport::Ok);
                }
                let capture = self
                    .app
                    .long_press_capturing(&self.desugar_localized_text(selector), duration)
                    .await?;
                self.write_press_frames(selector, &capture)?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only tap steps here"),
        }
    }

    pub(crate) async fn run_gesture_step(
        &mut self,
        step: &Step,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::ScrollUntilVisible(crate::ScrollUntilVisibleArgs {
                selector,
                direction,
                until,
                opts,
            }) => {
                let dir = parse_swipe_direction(direction)?;
                // One loop for every selector, `ocrText` included: it
                // looks at the tree and then at each `ocrText` the
                // selector names (`smix_driver::scroll_until`). What the
                // adapter adds is the session's locale for an `ocrText`
                // that named none — it is the one that knows it.
                let sel = self.with_session_locale(&self.desugar_localized_text(selector));
                let result = self
                    .app
                    .scroll(&sel, dir, until)
                    .await
                    .map(|()| RunStepReport::Ok)
                    .map_err(RunError::Sdk);
                block_outcome("scrollUntilVisible", opts, result)
            }
            Step::Swipe(crate::SwipeArgs { from, to }) => {
                self.app.swipe_at_coord(*from, *to).await?;
                Ok(RunStepReport::Ok)
            }
            Step::SwipeOver(crate::SwipeOverArgs { selector, from, to }) => {
                let desugared = self.desugar_localized_text(selector);
                let tree = self.app.tree().await?;
                // Both ends come from one reading of the tree. Resolving
                // twice would let the element move between them and swipe
                // from one place to somewhere else's four fifths.
                let ends = smix_host_coord_resolver::resolve_to_norm_point_in_box(
                    &tree, &desugared, *from,
                )
                .and_then(|a| {
                    smix_host_coord_resolver::resolve_to_norm_point_in_box(&tree, &desugared, *to)
                        .map(|b| (a, b))
                });
                let (a, b) = match ends {
                    Ok(pair) => pair,
                    // Not a fall back to shares of the screen. That is
                    // the form this one exists to replace, and silently
                    // swiping across the middle of the display instead
                    // would do something the flow did not ask for and
                    // report it as done.
                    Err(e) => {
                        return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                            code: Some(FailureCode::ElementNotFound),
                            message: format!(
                                "swipe over {}: {e:?}",
                                smix_sdk::describe_selector(&desugared)
                            ),
                            selector: Some(desugared.as_ref().clone()),
                            hint: Some(
                                "`over:` swipes between two points inside the named                                  element's box, so it needs that box. If the element                                  has no accessibility identity to name,                                  `swipe: { from, to }` takes shares of the screen                                  instead — that is the form `over:` exists to let                                  you stop using."
                                    .into(),
                            ),
                            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                        })));
                    }
                };
                self.app.swipe_at_coord(a, b).await?;
                Ok(RunStepReport::Ok)
            }
            Step::Pinch(crate::PinchArgs {
                at,
                spans,
                duration_ms,
                pan,
                run_up,
            }) => {
                let at = match at {
                    crate::PinchAt::Over(selector) => {
                        crate::PinchAt::Over(self.desugar_localized_text(selector).as_ref().clone())
                    }
                    point => point.clone(),
                };
                crate::pinch::run(self.app, &at, *spans, *duration_ms, *pan, *run_up).await?;
                Ok(RunStepReport::Ok)
            }
            Step::Drag(crate::DragArgs {
                from,
                to,
                hold_ms,
                duration_ms,
                release_ms,
            }) => {
                let a = self.drag_end(from, "from").await?;
                let b = self.drag_end(to, "to").await?;
                let drag = smix_input::Drag::new(a, b)
                    .with_hold_ms(*hold_ms)
                    .with_duration_ms(*duration_ms)
                    .with_release_ms(*release_ms);
                self.app.drag(&drag).await?;
                Ok(RunStepReport::Ok)
            }
            Step::HoverOn(crate::HoverOnArgs { selector }) => {
                let selector = self.desugar_localized_text(selector);
                crate::hover::run_on(self.app, &selector).await?;
                Ok(RunStepReport::Ok)
            }
            Step::HoverAway => {
                self.app.mouse(&smix_input::Mouse::Away).await?;
                Ok(RunStepReport::Ok)
            }
            Step::RightClickOn(crate::RightClickOnArgs { selector }) => {
                let selector = self.desugar_localized_text(selector);
                crate::mouse::run_right_click(self.app, &selector).await?;
                Ok(RunStepReport::Ok)
            }
            Step::MouseWheel(crate::MouseWheelArgs {
                selector,
                up,
                notches,
                ctrl,
            }) => {
                let selector = self.desugar_localized_text(selector);
                crate::mouse::run_wheel(self.app, &selector, *up, *notches, *ctrl).await?;
                Ok(RunStepReport::Ok)
            }
            Step::MouseDrag(crate::MouseDragArgs { from, to }) => {
                let from = self.desugar_localized_text(from).into_owned();
                let to = match to {
                    crate::MouseDragTo::Element(sel) => {
                        crate::MouseDragTo::Element(self.desugar_localized_text(sel).into_owned())
                    }
                    by => by.clone(),
                };
                crate::mouse::run_drag(self.app, &from, &to).await?;
                Ok(RunStepReport::Ok)
            }
            Step::Scroll => {
                self.app.scroll_screen(SwipeDirection::Down).await?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only gesture steps here"),
        }
    }
}

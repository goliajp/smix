//! Taps and gestures, and the point a touch goes to when the tree cannot say.

use crate::runtime::*;

/// How long a gesture looks for its element: what the step says, else the
/// usual bound.
fn looked_for(timeout_ms: Option<u64>) -> Duration {
    timeout_ms.map_or_else(smix_driver::TargetLook::usual, Duration::from_millis)
}

/// What is left of `look_for` for a look in the tree: nothing for a selector
/// the tree cannot read, which was looked for all that time already.
fn left_for(sel: &Selector, look_for: Duration) -> Duration {
    if names_a_point_off_the_tree(sel) {
        Duration::ZERO
    } else {
        look_for
    }
}

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Where on screen a selector the tree cannot read points to, waited
    /// for: a point as it is, `ocrText:` the middle of the words it
    /// recognises, an anchor plus a shift the anchor moved by it. `None`
    /// at once for every other selector, which the caller resolves in the
    /// tree: there is nothing here to wait for, and waiting the whole
    /// budget first held a long press by id 5 s before it began to look.
    /// `None` after the budget: the form was read and nothing was there.
    /// An anchored point off the screen is an error at once.
    pub(crate) async fn point_for_unreadable(
        &mut self,
        sel: &Selector,
        budget: Duration,
    ) -> Result<Option<(f64, f64)>, RunError> {
        if !names_a_point_off_the_tree(sel) {
            return Ok(None);
        }
        let sel = self.with_session_locale(sel);
        match smix_driver::locate_for(&crate::drag::Through(self.app), &sel, budget).await {
            Ok(at) => Ok(Some(at)),
            Err(e) if e.code == FailureCode::ElementNotFound => Ok(None),
            Err(e) => Err(RunError::Sdk(e)),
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
                timeout_ms,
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
                        let budget = smix_driver::poll::Budget::new(looked_for(*timeout_ms));
                        // cut to what is left, so the last attempt begins
                        // no later than the bound's end
                        let pause = || std::time::Duration::from_millis(100).min(budget.left());
                        let tapped = loop {
                            let look = budget.look();
                            // Not while something covers it: a sheet still
                            // going away, or a new one coming. The default
                            // tap waits for that; this one tapped through a
                            // transition, answered ok, and the app saw nothing.
                            if !self.ready_to_touch(desugared.as_ref()).await
                                && !budget.spent_by(look)
                            {
                                tokio::time::sleep(pause()).await;
                                continue;
                            }
                            // the runner looks for what is left of the bound
                            match self.app.tap_xcui(id, budget.left()).await {
                                Err(e)
                                    if e.code == FailureCode::ElementNotFound
                                        && !budget.spent_by(look) =>
                                {
                                    tokio::time::sleep(pause()).await;
                                }
                                other => break other,
                            }
                        };
                        match tapped {
                            Ok(()) => Ok(RunStepReport::Ok),
                            Err(e) if *optional && e.code == FailureCode::ElementNotFound => {
                                Ok(RunStepReport::skipped(format!(
                                    "optional tapOn (dispatch: xcui): element not found (id=\"{id}\"); skipped"
                                )))
                            }
                            Err(e) => Err(RunError::Sdk(e)),
                        }
                    }
                    Some(crate::TapDispatch::DaemonProxy) => {
                        let desugared = self.desugar_localized_text(selector);
                        match self
                            .app
                            .tap_with_mode(
                                &desugared,
                                smix_sdk::TapMode::DaemonProxySynthesize,
                                looked_for(*timeout_ms),
                            )
                            .await
                        {
                            Ok(()) => Ok(RunStepReport::Ok),
                            Err(e) if *optional && e.code == FailureCode::ElementNotFound => {
                                Ok(RunStepReport::skipped(format!(
                                    "optional tapOn (dispatch: daemonProxy): element not found ({}); skipped",
                                    smix_sdk::describe_selector(selector)
                                )))
                            }
                            Err(e) => Err(RunError::Sdk(e)),
                        }
                    }
                    None => {
                        let asked = timeout_ms.map(Duration::from_millis);
                        let tapped = self.run_tap(selector, *optional, asked).await;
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
            Step::DoubleTapOn(crate::DoubleTapOnArgs {
                selector,
                timeout_ms,
            }) => {
                let look_for = looked_for(*timeout_ms);
                let desugared = self.desugar_localized_text(selector);
                if let Some((nx, ny)) = self.point_for_unreadable(&desugared, look_for).await? {
                    self.app.double_tap_at_coord(nx, ny).await?;
                } else {
                    self.app
                        .double_tap(&desugared, left_for(&desugared, look_for))
                        .await?;
                }
                Ok(RunStepReport::Ok)
            }
            Step::RepeatTap(crate::RepeatTapArgs {
                selector,
                times,
                interval_ms,
                hold_ms,
                timeout_ms,
            }) => {
                self.app
                    .tap_burst(
                        &self.desugar_localized_text(selector),
                        *times,
                        *interval_ms,
                        *hold_ms,
                        looked_for(*timeout_ms),
                    )
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::LongPressOn(crate::LongPressOnArgs {
                selector,
                duration_ms,
                capture_during,
                timeout_ms,
            }) => {
                let look_for = looked_for(*timeout_ms);
                let duration = Duration::from_millis(*duration_ms);
                if !*capture_during {
                    let desugared = self.desugar_localized_text(selector);
                    if let Some((nx, ny)) = self.point_for_unreadable(&desugared, look_for).await? {
                        self.app
                            .long_press_at_coord(nx, ny, duration.as_millis() as u64)
                            .await?;
                    } else {
                        self.app
                            .long_press(&desugared, duration, left_for(&desugared, look_for))
                            .await?;
                    }
                    return Ok(RunStepReport::Ok);
                }
                let capture = self
                    .app
                    .long_press_capturing(
                        &self.desugar_localized_text(selector),
                        duration,
                        look_for,
                    )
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
                let over = self.with_session_locale(&self.desugar_localized_text(selector));
                let (a, b) = crate::placed::swipe_ends(self.app, &over, *from, *to).await?;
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
                let ends = [from, to]
                    .map(|end| self.with_session_locale(self.desugar_localized_text(end).as_ref()));
                let [a, b] = crate::drag::ends_at(self.app, &ends).await?;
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

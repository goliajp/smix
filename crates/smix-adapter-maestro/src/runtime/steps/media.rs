//! Screenshots, recordings, and the frames kept when a step times out.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Write the frames taken during a press, and refuse to call the
    /// step done when none of them can be placed inside it.
    ///
    /// `captureDuring` promises a frame of the held state. Writing
    /// frames that might be of the resting screen and reporting Ok
    /// would hand back exactly the artefact that misled the consumer
    /// who asked for this — a resting screen read as a pressed one.
    pub(crate) fn write_press_frames(
        &self,
        selector: &Selector,
        capture: &smix_sdk::PressCapture,
    ) -> Result<(), ExpectationFailure> {
        let during = capture.during_press().count();
        if during == 0 {
            let why = capture
                .frames
                .iter()
                .find_map(|f| match &f.placement {
                    smix_driver::FramePlacement::DuringPress => None,
                    smix_driver::FramePlacement::Outside(w)
                    | smix_driver::FramePlacement::Uncertain(w) => Some(w.clone()),
                })
                .or_else(|| {
                    capture
                        .capture_stopped
                        .as_ref()
                        .map(|e| format!("capturing stopped: {e}"))
                })
                .unwrap_or_else(|| "no frame was captured at all".to_string());
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "longPressOn captureDuring: {} frame(s) captured, none of them \
                     provably while the touch was down — {why}",
                    capture.frames.len()
                ),
                selector: Some(selector.clone()),
                suggestions: vec![
                    "Raise `duration:` — the hold has to outlast one capture (~230ms) \
                     plus resolving the element"
                        .to_string(),
                ],
                ..FailureInit::caused_by(smix_sdk::Cause::Unknown)
            }));
        }
        let dir = match self.capture_sink_dir() {
            Some(d) => d,
            None => {
                return Err(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: "longPressOn captureDuring: nowhere to write frames — \
                              neither --debug-output, a working directory, nor a home \
                              directory could be resolved"
                        .to_string(),
                    ..FailureInit::caused_by(smix_sdk::Cause::Host)
                }));
            }
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("longPressOn captureDuring: mkdir {dir:?} failed: {e}"),
                ..FailureInit::caused_by(smix_sdk::Cause::Host)
            }));
        }
        let stem = format!("press-{}", capture.timing.sent_ms);
        let mut written: Vec<String> = Vec::new();
        for (i, frame) in capture.frames.iter().enumerate() {
            let label = match frame.placement {
                smix_driver::FramePlacement::DuringPress => "during",
                smix_driver::FramePlacement::Outside(_) => "outside",
                smix_driver::FramePlacement::Uncertain(_) => "unplaced",
            };
            let path = dir.join(format!("{stem}-{i}-{label}.png"));
            match std::fs::write(&path, &frame.png) {
                Ok(()) => written.push(path.display().to_string()),
                Err(e) => eprintln!("WARN: longPressOn captureDuring: write {path:?}: {e}"),
            }
        }
        eprintln!(
            "longPressOn captureDuring: {} frame(s), {during} during the press → {}",
            capture.frames.len(),
            written
                .first()
                .map_or_else(|| dir.display().to_string(), Clone::clone)
        );
        Ok(())
    }

    /// Where artefacts go when the consumer named no directory. Same
    /// three-tier resolution as the timeout dump.
    pub(crate) fn capture_sink_dir(&self) -> Option<PathBuf> {
        if let Some(d) = self.debug_output.as_ref() {
            return Some(d.clone());
        }
        std::env::current_dir()
            .ok()
            .map(|c| c.join(".smix").join("press"))
            .or_else(|| smix_lease::store::machine_root().map(|r| r.join("press")))
    }

    /// Capture screenshot + a11y tree at the moment of a
    /// wait timeout and write to a well-known path so post-mortem
    /// triage always has a visual + tree snapshot. Runs even when the
    /// consumer did NOT pass `--debug-output`. Returns a
    /// human-readable hint containing the written paths (both, either,
    /// or an error explanation on partial failure) suitable for
    /// concatenation into an ExpectationFailure hint.
    ///
    /// Sink path resolution:
    /// 1. If `self.debug_output` is set, write into it — same dir as
    ///    per-step debug artifacts, so consumers with `--debug-output`
    ///    already wired see the timeout capture in the expected place.
    /// 2. Else try `<CWD>/.smix/timeouts/` — same convention as the
    ///    other CLI-scoped smix data (session persistence, flow
    ///    attempts). Preferred for repo-scoped triage; the dir is
    ///    already in most gitignores.
    /// 3. Else fall back to `~/.local/share/smix/timeouts/` — matches
    ///    the runner-sources / flow-attempts sink location.
    pub(crate) async fn capture_timeout_dump(&self, verb: &str) -> Option<String> {
        let ts_ms: u64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let base_name = format!("timeout-{verb}-{ts_ms}");
        let dir: PathBuf = if let Some(d) = self.debug_output.as_ref() {
            d.clone()
        } else {
            let local = std::env::current_dir()
                .ok()
                .map(|c| c.join(".smix").join("timeouts"));
            let home = smix_lease::store::machine_root().map(|r| r.join("timeouts"));
            local.or(home)?
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("WARN: timeout capture: mkdir {dir:?} failed: {e}");
            return None;
        }
        let png_path = dir.join(format!("{base_name}.png"));
        let tree_path = dir.join(format!("{base_name}.tree.json"));

        let mut segments: Vec<String> = Vec::new();
        match self.app.screenshot().await {
            Ok(bytes) => match std::fs::write(&png_path, &bytes) {
                Ok(_) => segments.push(format!("screenshot={}", png_path.display())),
                Err(e) => {
                    eprintln!("WARN: v1.0.22 timeout capture: write {png_path:?} failed: {e}");
                }
            },
            Err(e) => {
                eprintln!("WARN: v1.0.22 timeout capture: screenshot failed: {e}");
            }
        }
        match self.app.tree().await {
            Ok(tree) => match serde_json::to_string_pretty(&smix_sdk::masked(&tree)) {
                Ok(json) => match std::fs::write(&tree_path, self.scrubbed(json)) {
                    Ok(_) => segments.push(format!("tree={}", tree_path.display())),
                    Err(e) => {
                        eprintln!("WARN: v1.0.22 timeout capture: write {tree_path:?} failed: {e}")
                    }
                },
                Err(e) => eprintln!("WARN: v1.0.22 timeout capture: tree serialize failed: {e}"),
            },
            Err(e) => {
                eprintln!("WARN: v1.0.22 timeout capture: tree failed: {e}");
            }
        }
        if segments.is_empty() {
            None
        } else {
            Some(segments.join(" "))
        }
    }

    pub(crate) async fn run_media_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::TakeScreenshot(crate::TakeScreenshotArgs {
                path,
                annotations,
                crop_on,
                window,
            }) => {
                let crop = match crop_on {
                    Some(sel) => Some(self.crop_target(sel).await?),
                    None => None,
                };
                let frame = if *window {
                    Some(self.app.window_bounds(self.last_bundle.as_deref()).await?)
                } else {
                    None
                };
                let mut bytes = self.app.screenshot().await?;
                if let Some(crop) = &crop {
                    bytes = smix_sdk::crop_to(&bytes, crop)?;
                }
                if let Some(frame) = &frame {
                    bytes = smix_sdk::crop_to_window(&bytes, frame)?;
                }
                // Compose annotations onto the PNG BEFORE writing.
                // Empty annotations = plain screenshot.
                // Selector-relative positions are unsupported in this
                // yaml verb: callers use `{x, y}` or `{nx, ny}`
                // shapes. A Selector shape logs a warning and skips.
                if !annotations.is_empty() {
                    match crate::annotate_bridge::render_yaml_annotations(&bytes, annotations) {
                        Ok((annotated, extra_warns)) => {
                            bytes = annotated;
                            warnings.extend(extra_warns);
                        }
                        Err(e) => {
                            warnings.push(format!(
                                "takeScreenshot annotate: {e}; falling back to unannotated screenshot"
                            ));
                        }
                    }
                }
                if let Some(p) = path {
                    let yaml_path = std::path::Path::new(p);
                    let written = crate::output::write_yaml_output(
                        yaml_path,
                        &bytes,
                        crate::output::OutputIntent::LoadBearing,
                    )
                    .map_err(|e| {
                        RunError::Io(format!(
                            "takeScreenshot write {p:?}: {e}; {} bytes captured but not persisted",
                            bytes.len()
                        ))
                    })?;
                    if written != yaml_path {
                        warnings.push(format!(
                            "takeScreenshot: yaml path {p:?} had no image extension; auto-appended → {written:?}"
                        ));
                    }
                }
                Ok(RunStepReport::Ok)
            }
            Step::AssertVideo(crate::AssertVideoArgs {
                selector,
                playing,
                within_ms,
            }) => {
                let watched = self.desugar_localized_text(selector).into_owned();
                self.assert_video(&watched, *playing, *within_ms).await
            }
            Step::StartRecording(crate::StartRecordingArgs { path }) => {
                self.app.start_recording(path).await?;
                Ok(RunStepReport::Ok)
            }
            Step::StopRecording => {
                self.app.stop_recording().await?;
                Ok(RunStepReport::Ok)
            }
            Step::AssertScreenshot(crate::AssertScreenshotArgs {
                path,
                threshold,
                mask,
                crop_on,
            }) => {
                let abs = self.base_dir.join(path);
                let compare = match threshold {
                    crate::ScreenshotThreshold::Hash(c) => smix_sdk::ScreenshotCompare::Hash {
                        max_hamming: c.unwrap_or(5),
                    },
                    crate::ScreenshotThreshold::Percentage(raw) => {
                        smix_sdk::ScreenshotCompare::Pixels {
                            min_match_percent: self.match_percent(raw)?,
                        }
                    }
                };
                let crop = match crop_on {
                    Some(sel) => Some(self.crop_target(sel).await?),
                    None => None,
                };
                let outcome = self
                    .app
                    .assert_screenshot(&smix_sdk::ScreenshotCheck {
                        baseline: &abs,
                        compare,
                        masks: mask,
                        crop,
                    })
                    .await?;
                if let smix_sdk::AssertScreenshotOutcome::Recorded { path } = outcome {
                    warnings.push(format!(
                        "assertScreenshot: auto-recorded baseline at {} (first run; subsequent runs will diff against it)",
                        path.display()
                    ));
                }
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only media steps here"),
        }
    }
}

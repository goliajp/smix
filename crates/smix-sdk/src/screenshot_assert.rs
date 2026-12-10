use super::*;

/// Nucleus of `App::assert_screenshot`. Wraps fs IO, the crop and the comparison
/// without any `App` dependency, so it can be exercised in host-side
/// unit tests. Helper fn — not a user-facing capability.
pub fn assert_screenshot_inner(
    captured: &[u8],
    check: &ScreenshotCheck<'_>,
    strict: bool,
) -> Result<AssertScreenshotOutcome, ExpectationFailure> {
    use std::io::ErrorKind;
    let baseline_path = check.baseline;
    let masks = check.masks;
    let cropped;
    let png_bytes = match &check.crop {
        Some(crop) => {
            cropped = crop_to(captured, crop)?;
            cropped.as_slice()
        }
        None => captured,
    };
    let baseline_bytes = match std::fs::read(baseline_path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if strict {
                return Err(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "assert_screenshot: baseline missing at {} and SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD=1 set; record a baseline first",
                        baseline_path.display()
                    ),
                    suggestions: vec![
                        "Run once without SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD to auto-record"
                            .into(),
                    ],
                    ..FailureInit::caused_by(smix_error::Cause::Host)
                }));
            }
            // auto-record: ensure parent dir exists + write current PNG.
            if let Some(parent) = baseline_path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|e| {
                    ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!(
                            "assert_screenshot: failed to create baseline parent dir {}: {e}",
                            parent.display()
                        ),
                        ..FailureInit::caused_by(smix_error::Cause::Host)
                    })
                })?;
            }
            std::fs::write(baseline_path, png_bytes).map_err(|e| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "assert_screenshot: failed to write baseline {}: {e}",
                        baseline_path.display()
                    ),
                    ..FailureInit::caused_by(smix_error::Cause::Host)
                })
            })?;
            return Ok(AssertScreenshotOutcome::Recorded {
                path: baseline_path.to_path_buf(),
            });
        }
        Err(e) => {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "assert_screenshot: failed to read baseline {}: {e}",
                    baseline_path.display()
                ),
                ..FailureInit::caused_by(smix_error::Cause::Host)
            }));
        }
    };

    // The same masks on both: a region is left out of the comparison,
    // not out of one side of it.
    let max_hamming = match check.compare {
        ScreenshotCompare::Hash { max_hamming } => max_hamming,
        ScreenshotCompare::Pixels { min_match_percent } => {
            let percent = screenshot_compare::judge_pixels(
                png_bytes,
                &baseline_bytes,
                min_match_percent,
                masks,
            )
            .map_err(|mut e| {
                e.message = format!("{} (baseline {})", e.message, baseline_path.display());
                e
            })?;
            return Ok(AssertScreenshotOutcome::MatchedPixels { percent });
        }
    };
    let h_current = screenshot_hash::compute_dhash_masked(png_bytes, masks)?;
    let h_baseline = screenshot_hash::compute_dhash_masked(&baseline_bytes, masks)?;
    let hamming = screenshot_hash::hamming_distance(h_current, h_baseline);
    if hamming <= max_hamming {
        Ok(AssertScreenshotOutcome::Matched { hamming })
    } else {
        Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::AssertionFailed),
            message: format!(
                "assertScreenshot: dhash hamming distance {hamming} exceeds threshold {max_hamming} (baseline {})",
                baseline_path.display()
            ),
            suggestions: vec![
                "Re-record baseline (delete the file) if the UI intentionally changed".into(),
                "Or pin/wait for animations to settle before assertScreenshot".into(),
            ],
            ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
        }))
    }
}

/// Outcome of [`App::assert_screenshot`]. Distinguishes the
/// first-run "auto-record baseline" path (which writes the captured PNG to
/// disk and treats as Ok) from the steady-state diff path (which compares
/// dhash hamming distance against the recorded baseline).
#[derive(Clone, Debug, PartialEq)]
pub enum AssertScreenshotOutcome {
    /// First run — baseline did not exist, captured PNG was written to
    /// `path`. Subsequent runs will diff against this file.
    Recorded {
        /// Absolute path written.
        path: std::path::PathBuf,
    },
    /// Baseline existed and matched within tolerance; `hamming` is the
    /// observed dhash distance (≤ max_hamming).
    Matched {
        /// dhash hamming distance against baseline.
        hamming: u32,
    },
    /// Baseline existed and enough pixels matched; `percent` is the
    /// observed share (≥ the required one).
    MatchedPixels {
        /// Share of compared pixels that matched, 0..=100.
        percent: f64,
    },
}

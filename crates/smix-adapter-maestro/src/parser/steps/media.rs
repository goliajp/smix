//! Screenshots and recordings.

use crate::parser::*;

// `assertScreenshot: "path"` scalar.
// Also accepts the mapping form `{ path, threshold?, mask? }`.
// `threshold` passes through to the dhash max_hamming; `mask` regions
// are left out of the comparison on both frames.
pub(crate) fn parse_assert_screenshot(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::AssertScreenshot(crate::AssertScreenshotArgs {
            path: s.clone(),
            threshold: crate::ScreenshotThreshold::Hash(None),
            mask: Vec::new(),
            crop_on: None,
        })),
        Value::Mapping(map) => {
            reject_unknown_keys(
                map,
                "assertScreenshot",
                "assertScreenshot",
                &["path", "threshold", "thresholdPercentage", "mask", "cropOn"],
                &[
                    ("label", "smix does not carry out a per-step label here"),
                    (
                        "optional",
                        "smix does not carry out `optional` on assertScreenshot",
                    ),
                ],
            )?;
            let path = map
                .get(Value::String("path".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::MissingField("assertScreenshot.path".into()))?
                .to_string();
            let max_hamming = match map.get(Value::String("threshold".into())) {
                None => None,
                Some(t) => match t.as_u64() {
                    Some(n) if n <= u32::MAX as u64 => Some(n as u32),
                    _ => {
                        return Err(ParseError::InvalidValue {
                            field: "assertScreenshot.threshold".into(),
                            reason: format!(
                                "expected unsigned integer ≤ u32::MAX (dhash hamming distance), got {t:?}"
                            ),
                        });
                    }
                },
            };
            let mask = match map.get(Value::String("mask".into())) {
                None => Vec::new(),
                Some(Value::Sequence(seq)) => {
                    let mut regions = Vec::with_capacity(seq.len());
                    for (i, item) in seq.iter().enumerate() {
                        let r = item.as_mapping().ok_or_else(|| ParseError::InvalidValue {
                            field: format!("assertScreenshot.mask[{i}]"),
                            reason: format!(
                                "expected mapping {{x, y, width, height}}, got {item:?}"
                            ),
                        })?;
                        let f = |k: &str| -> Result<f64, ParseError> {
                            r.get(Value::String(k.into()))
                                .and_then(Value::as_f64)
                                .ok_or_else(|| ParseError::InvalidValue {
                                    field: format!("assertScreenshot.mask[{i}].{k}"),
                                    reason: "expected float (0..1 fraction)".into(),
                                })
                        };
                        regions.push(crate::MaskRegion {
                            x: f("x")?,
                            y: f("y")?,
                            width: f("width")?,
                            height: f("height")?,
                        });
                    }
                    regions
                }
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "assertScreenshot.mask".into(),
                        reason: format!("expected sequence of bbox mappings, got {other:?}"),
                    });
                }
            };
            let percentage = match map.get(Value::String("thresholdPercentage".into())) {
                None => None,
                // maestro reads it as a string and evaluates variables in it
                // when the step runs; a bare number is the same thing written
                // without quotes.
                Some(Value::String(t)) => Some(t.trim().to_string()),
                Some(Value::Number(n)) => Some(n.to_string()),
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "assertScreenshot.thresholdPercentage".into(),
                        reason: format!(
                            "expected a number (the least share, 0 to 100, of pixels that \
                             must match) or a string that evaluates to one, got {other:?}"
                        ),
                    });
                }
            };
            let threshold = match (max_hamming, percentage) {
                (Some(_), Some(_)) => {
                    return Err(ParseError::InvalidValue {
                        field: "assertScreenshot".into(),
                        reason: "`threshold` and `thresholdPercentage` measure different \
                                 things — the most differing bits of a perceptual hash, and \
                                 the least share of pixels that must match — so name one"
                            .into(),
                    });
                }
                (_, Some(p)) => crate::ScreenshotThreshold::Percentage(p),
                (h, None) => crate::ScreenshotThreshold::Hash(h),
            };
            let crop_on = match map.get(Value::String("cropOn".into())) {
                None => None,
                Some(v) => Some(selector_under(v, "assertScreenshot.cropOn")?),
            };
            Ok(Step::AssertScreenshot(crate::AssertScreenshotArgs {
                path,
                threshold,
                mask,
                crop_on,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "assertScreenshot".into(),
            reason: format!("expected string or mapping form, got {other:?}"),
        }),
    }
}

// `startRecording: <path>` scalar string only.
pub(crate) fn parse_start_recording(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::StartRecording(crate::StartRecordingArgs {
            path: s.clone(),
        })),
        other => Err(ParseError::InvalidValue {
            field: "startRecording".into(),
            reason: format!("expected output file path string, got {other:?}"),
        }),
    }
}

// takeScreenshot accepts three shapes:
//   `takeScreenshot: "name"`          — string path
//   `- takeScreenshot`                 — bare (None ⇒ discard bytes)
//   `takeScreenshot: { name, annotate }` — long form with annotations
pub(crate) fn parse_take_screenshot(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::Null => Ok(Step::TakeScreenshot(crate::TakeScreenshotArgs {
            path: None,
            annotations: Vec::new(),
            crop_on: None,
            window: false,
        })),
        Value::String(s) => Ok(Step::TakeScreenshot(crate::TakeScreenshotArgs {
            path: Some(s.clone()),
            annotations: Vec::new(),
            crop_on: None,
            window: false,
        })),
        Value::Mapping(m) => {
            // Long form: { name? | path?, annotate?, cropOn? }. It used to
            // read those and walk past every other key.
            reject_unknown_keys(
                m,
                "takeScreenshot",
                "takeScreenshot",
                &["name", "path", "annotate", "cropOn", "window"],
                &[
                    ("label", "smix does not carry out a per-step label here"),
                    (
                        "optional",
                        "smix does not carry out `optional` on takeScreenshot",
                    ),
                ],
            )?;
            let crop_on = match m.get(Value::String("cropOn".into())) {
                None => None,
                Some(v) => Some(selector_under(v, "takeScreenshot.cropOn")?),
            };
            let window = match m.get(Value::String("window".into())) {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "takeScreenshot.window".into(),
                        reason: format!("expected true or false, got {other:?}"),
                    });
                }
            };
            if window && crop_on.is_some() {
                return Err(ParseError::InvalidValue {
                    field: "takeScreenshot".into(),
                    reason: "`window: true` and `cropOn` each choose the region kept; give one"
                        .into(),
                });
            }
            let path = m
                .get(Value::String("name".into()))
                .or_else(|| m.get(Value::String("path".into())))
                .and_then(|x| x.as_str())
                .map(String::from);
            let annotations = match m.get(Value::String("annotate".into())) {
                Some(Value::Sequence(seq)) => {
                    let mut out = Vec::with_capacity(seq.len());
                    for (idx, item) in seq.iter().enumerate() {
                        // Each item is a single-key mapping like
                        // `- circle: { at: ..., color: ..., radius: ... }`.
                        let field_prefix = format!("takeScreenshot.annotate[{idx}]");
                        let item_map =
                            item.as_mapping().ok_or_else(|| ParseError::InvalidValue {
                                field: field_prefix.clone(),
                                reason: format!("expected single-key mapping, got {item:?}"),
                            })?;
                        let mut entries = item_map.iter();
                        let (Some((kind_key, body)), None) = (entries.next(), entries.next())
                        else {
                            return Err(ParseError::InvalidValue {
                                field: field_prefix.clone(),
                                reason: format!(
                                    "expected exactly one key (circle/arrow/text/box/line), got {} keys",
                                    item_map.len()
                                ),
                            });
                        };
                        let kind = kind_key.as_str().ok_or_else(|| ParseError::InvalidValue {
                            field: field_prefix.clone(),
                            reason: "annotation kind must be a string".into(),
                        })?;
                        let spec = crate::parse_annotation_from_kind(kind, body).map_err(|e| {
                            ParseError::InvalidValue {
                                field: format!("{field_prefix}.{kind}"),
                                reason: e,
                            }
                        })?;
                        out.push(spec);
                    }
                    out
                }
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "takeScreenshot.annotate".into(),
                        reason: format!("expected list, got {other:?}"),
                    });
                }
                None => Vec::new(),
            };
            Ok(Step::TakeScreenshot(crate::TakeScreenshotArgs {
                path,
                annotations,
                crop_on,
                window,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "takeScreenshot".into(),
            reason: format!("expected string, mapping, or null, got {other:?}"),
        }),
    }
}

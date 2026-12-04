use super::*;

/// One annotation composed onto a screenshot output. Position
/// resolves against pixel/normalized coords or a smix `Selector`
/// (adapter runtime resolves selector → pixel at screenshot time via
/// the a11y tree).
///
/// Serialization: externally-tagged with PascalCase (matches
/// `parse_annotation_from_kind`'s wrapper).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnnotationSpec {
    /// Filled circle overlay.
    Circle {
        /// Center position.
        at: AnnotationPos,
        /// Color spec (named / #hex / rgb() / rgba()).
        #[serde(default = "default_annotation_color")]
        color: String,
        /// Radius in pixels.
        #[serde(default = "default_annotation_radius")]
        radius: i32,
        /// Stroke width in pixels.
        #[serde(default = "default_annotation_stroke")]
        stroke: i32,
    },
    /// Line from → to.
    Line {
        /// Line start position.
        from: AnnotationPos,
        /// Line end position.
        to: AnnotationPos,
        /// Color spec.
        #[serde(default = "default_annotation_color_line")]
        color: String,
        /// Stroke width.
        #[serde(default = "default_annotation_stroke_line")]
        stroke: i32,
    },
    /// Arrow from → to.
    Arrow {
        /// Arrow start position.
        from: AnnotationPos,
        /// Arrow tip position.
        to: AnnotationPos,
        /// Color spec.
        #[serde(default = "default_annotation_color_line")]
        color: String,
        /// Stroke width.
        #[serde(default = "default_annotation_stroke_arrow")]
        stroke: i32,
    },
    /// Text label.
    Text {
        /// Text baseline start position.
        at: AnnotationPos,
        /// Text content.
        content: String,
        /// Color spec.
        #[serde(default = "default_annotation_color_text")]
        color: String,
        /// Font size in pixels.
        #[serde(default = "default_annotation_font_size")]
        size: f32,
    },
    /// Rectangle outline.
    Box {
        /// Top-left position.
        at: AnnotationPos,
        /// Width in pixels.
        width: i32,
        /// Height in pixels.
        height: i32,
        /// Color spec.
        #[serde(default = "default_annotation_color_line")]
        color: String,
        /// Stroke width.
        #[serde(default = "default_annotation_stroke_line")]
        stroke: i32,
    },
}

/// Position spec for an annotation. Three shapes:
/// - `{ x: 100, y: 100 }` — absolute pixel
/// - `{ nx: 0.5, ny: 0.5 }` — normalized 0..1 (viewport-relative)
/// - `{ id: "submit-btn" }` — smix Selector — resolved against a11y
///   tree at capture time; center of the matched element used
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AnnotationPos {
    /// Absolute pixel position.
    Pixel {
        /// X coordinate in pixels.
        x: i32,
        /// Y coordinate in pixels.
        y: i32,
    },
    /// Normalized 0..1 position (viewport-relative).
    Normalized {
        /// Normalized X (0.0 = left, 1.0 = right).
        nx: f32,
        /// Normalized Y (0.0 = top, 1.0 = bottom).
        ny: f32,
    },
    /// Selector — resolved to element center at render time via a11y tree.
    Selector(Selector),
}

fn default_annotation_color() -> String {
    "red".into()
}
fn default_annotation_color_line() -> String {
    "cyan".into()
}
fn default_annotation_color_text() -> String {
    "white".into()
}
fn default_annotation_radius() -> i32 {
    30
}
fn default_annotation_stroke() -> i32 {
    3
}
fn default_annotation_stroke_line() -> i32 {
    2
}
fn default_annotation_stroke_arrow() -> i32 {
    4
}
fn default_annotation_font_size() -> f32 {
    20.0
}

/// Parse an [`AnnotationSpec`] from a yaml annotation
/// entry like `circle: { at: ..., color: ..., radius: ... }`. `kind`
/// is the outer key (`circle`/`arrow`/`text`/`box`/`line`); `body` is
/// the mapping value. Returns human-readable error string on shape
/// mismatch for the parser to wrap into `ParseError::InvalidValue`.
pub(crate) fn parse_annotation_from_kind(
    kind: &str,
    body: &serde_norway::Value,
) -> Result<AnnotationSpec, String> {
    let m = body
        .as_mapping()
        .ok_or_else(|| format!("expected mapping body for `{kind}`, got {body:?}"))?;
    let get_str = |field: &str| -> Option<String> {
        m.get(serde_norway::Value::String(field.into()))?
            .as_str()
            .map(String::from)
    };
    let get_i32 = |field: &str, default: i32| -> Result<i32, String> {
        match m.get(serde_norway::Value::String(field.into())) {
            None => Ok(default),
            Some(v) => v
                .as_i64()
                .map(|n| n as i32)
                .ok_or_else(|| format!("`{field}` must be integer, got {v:?}")),
        }
    };
    let get_f32 = |field: &str, default: f32| -> Result<f32, String> {
        match m.get(serde_norway::Value::String(field.into())) {
            None => Ok(default),
            Some(v) => v
                .as_f64()
                .or_else(|| v.as_i64().map(|n| n as f64))
                .map(|n| n as f32)
                .ok_or_else(|| format!("`{field}` must be number, got {v:?}")),
        }
    };
    let get_pos = |field: &str| -> Result<AnnotationPos, String> {
        let v = m
            .get(serde_norway::Value::String(field.into()))
            .ok_or_else(|| format!("missing `{field}`"))?;
        let vm = v
            .as_mapping()
            .ok_or_else(|| format!("`{field}` must be mapping, got {v:?}"))?;
        if let (Some(x), Some(y)) = (
            vm.get(serde_norway::Value::String("x".into()))
                .and_then(|v| v.as_i64()),
            vm.get(serde_norway::Value::String("y".into()))
                .and_then(|v| v.as_i64()),
        ) {
            return Ok(AnnotationPos::Pixel {
                x: x as i32,
                y: y as i32,
            });
        }
        if let (Some(nx), Some(ny)) = (
            vm.get(serde_norway::Value::String("nx".into()))
                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64))),
            vm.get(serde_norway::Value::String("ny".into()))
                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64))),
        ) {
            return Ok(AnnotationPos::Normalized {
                nx: nx as f32,
                ny: ny as f32,
            });
        }
        Err(format!(
            "`{field}` must have {{x, y}} (pixel) or {{nx, ny}} (normalized) — got {v:?}"
        ))
    };

    match kind {
        "circle" => Ok(AnnotationSpec::Circle {
            at: get_pos("at")?,
            color: get_str("color").unwrap_or_else(default_annotation_color),
            radius: get_i32("radius", default_annotation_radius())?,
            stroke: get_i32("stroke", default_annotation_stroke())?,
        }),
        "arrow" => Ok(AnnotationSpec::Arrow {
            from: get_pos("from")?,
            to: get_pos("to")?,
            color: get_str("color").unwrap_or_else(default_annotation_color_line),
            stroke: get_i32("stroke", default_annotation_stroke_arrow())?,
        }),
        "text" => Ok(AnnotationSpec::Text {
            at: get_pos("at")?,
            content: get_str("content").ok_or_else(|| "missing `content`".to_string())?,
            color: get_str("color").unwrap_or_else(default_annotation_color_text),
            size: get_f32("size", default_annotation_font_size())?,
        }),
        "box" => Ok(AnnotationSpec::Box {
            at: get_pos("at")?,
            width: get_i32("width", 100)?,
            height: get_i32("height", 100)?,
            color: get_str("color").unwrap_or_else(default_annotation_color_line),
            stroke: get_i32("stroke", default_annotation_stroke_line())?,
        }),
        "line" => Ok(AnnotationSpec::Line {
            from: get_pos("from")?,
            to: get_pos("to")?,
            color: get_str("color").unwrap_or_else(default_annotation_color_line),
            stroke: get_i32("stroke", default_annotation_stroke_line())?,
        }),
        other => Err(format!("unknown annotation kind `{other}`")),
    }
}

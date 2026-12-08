use super::*;
use crate::parser::{nested_keys, opt_str, required_str};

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

/// A number an annotation reads as pixels or as a share.
fn number(m: &serde_norway::Mapping, field: &str, key: &str) -> Result<Option<f64>, ParseError> {
    let Some(v) = m.get(serde_norway::Value::String(key.into())) else {
        return Ok(None);
    };
    match v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)) {
        Some(n) => Ok(Some(n)),
        None => Err(ParseError::InvalidValue {
            field: format!("{field}.{key}"),
            reason: format!("expected a number, got {v:?}"),
        }),
    }
}

/// `{ x, y }` in pixels or `{ nx, ny }` as shares of the screen; one pair,
/// since the other would be dropped.
fn position(
    m: &serde_norway::Mapping,
    field: &str,
    key: &str,
) -> Result<AnnotationPos, ParseError> {
    let field = format!("{field}.{key}");
    let v = m
        .get(serde_norway::Value::String(key.into()))
        .ok_or_else(|| ParseError::MissingField(field.clone()))?;
    let bad = || ParseError::InvalidValue {
        field: field.clone(),
        reason: format!("expected `{{ x, y }}` in pixels or `{{ nx, ny }}` as shares, got {v:?}"),
    };
    let vm = v.as_mapping().ok_or_else(bad)?;
    nested_keys(vm, &field, "annotate.position")?;
    let at = |k: &str| number(vm, &field, k);
    match (at("x")?, at("y")?, at("nx")?, at("ny")?) {
        (Some(x), Some(y), None, None) if x.fract() == 0.0 && y.fract() == 0.0 => {
            Ok(AnnotationPos::Pixel {
                x: x as i32,
                y: y as i32,
            })
        }
        (None, None, Some(nx), Some(ny)) => Ok(AnnotationPos::Normalized {
            nx: nx as f32,
            ny: ny as f32,
        }),
        _ => Err(bad()),
    }
}

/// Parse one annotation, `circle: { at: ..., color: ..., radius: ... }`:
/// `kind` is the outer key, `body` its mapping, `field` where it sits.
pub(crate) fn parse_annotation_from_kind(
    kind: &str,
    body: &serde_norway::Value,
    field: &str,
) -> Result<AnnotationSpec, ParseError> {
    let m = body.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: field.into(),
        reason: format!("expected mapping body for `{kind}`, got {body:?}"),
    })?;
    nested_keys(m, field, &format!("annotate.{kind}"))?;
    let color = |default: fn() -> String| -> Result<String, ParseError> {
        Ok(opt_str(m, field, "color")?.map_or_else(default, String::from))
    };
    let whole = |key: &str, default: i32| -> Result<i32, ParseError> {
        match number(m, field, key)? {
            None => Ok(default),
            Some(n) if n.fract() == 0.0 => Ok(n as i32),
            Some(n) => Err(ParseError::InvalidValue {
                field: format!("{field}.{key}"),
                reason: format!("expected a whole number, got {n}"),
            }),
        }
    };
    let pos = |key: &str| position(m, field, key);
    Ok(match kind {
        "circle" => AnnotationSpec::Circle {
            at: pos("at")?,
            color: color(default_annotation_color)?,
            radius: whole("radius", default_annotation_radius())?,
            stroke: whole("stroke", default_annotation_stroke())?,
        },
        "arrow" => AnnotationSpec::Arrow {
            from: pos("from")?,
            to: pos("to")?,
            color: color(default_annotation_color_line)?,
            stroke: whole("stroke", default_annotation_stroke_arrow())?,
        },
        "text" => AnnotationSpec::Text {
            at: pos("at")?,
            content: required_str(m, field, "content")?.to_string(),
            color: color(default_annotation_color_text)?,
            size: number(m, field, "size")?.map_or_else(default_annotation_font_size, |n| n as f32),
        },
        "box" => AnnotationSpec::Box {
            at: pos("at")?,
            width: whole("width", 100)?,
            height: whole("height", 100)?,
            color: color(default_annotation_color_line)?,
            stroke: whole("stroke", default_annotation_stroke_line())?,
        },
        _ => AnnotationSpec::Line {
            from: pos("from")?,
            to: pos("to")?,
            color: color(default_annotation_color_line)?,
            stroke: whole("stroke", default_annotation_stroke_line())?,
        },
    })
}

//! Location, orientation and media on the device.

use crate::parser::*;

// `setLocation: { latitude, longitude }`. Both required f64.
pub(crate) fn parse_set_location(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "setLocation".into(),
        reason: "expected a mapping with latitude / longitude".into(),
    })?;
    let latitude = map
        .get(Value::String("latitude".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField("setLocation.latitude".into()))?;
    let longitude = map
        .get(Value::String("longitude".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::MissingField("setLocation.longitude".into()))?;
    Ok(Step::SetLocation(crate::SetLocationArgs {
        latitude,
        longitude,
    }))
}

/// `clearLocation`, which takes nothing.
///
/// A device has one location, so there is nothing to narrow it to. An
/// argument here means the reader believes they scoped it to something,
/// and the yaml would go on doing something else in silence.
pub(crate) fn parse_clear_location(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::Null => Ok(Step::ClearLocation),
        other => Err(ParseError::InvalidValue {
            field: "clearLocation".into(),
            reason: format!("takes no arguments, got {other:?}"),
        }),
    }
}

// `travel: { points: [{ latitude, longitude }, ...], speed_mps?: f64 }`.
// >=2 waypoints required, per `simctl location start` semantics.
pub(crate) fn parse_travel(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "travel".into(),
        reason: "expected a mapping with points (and optional speed_mps)".into(),
    })?;
    let points_val = map
        .get(Value::String("points".into()))
        .ok_or_else(|| ParseError::MissingField("travel.points".into()))?;
    let seq = match points_val {
        Value::Sequence(s) => s,
        other => {
            return Err(ParseError::InvalidValue {
                field: "travel.points".into(),
                reason: format!("expected sequence, got {other:?}"),
            });
        }
    };
    let mut points: Vec<(f64, f64)> = Vec::with_capacity(seq.len());
    for (i, pt) in seq.iter().enumerate() {
        let pm = pt.as_mapping().ok_or_else(|| ParseError::InvalidValue {
            field: format!("travel.points[{i}]"),
            reason: format!("expected mapping {{latitude, longitude}}, got {pt:?}"),
        })?;
        let lat = pm
            .get(Value::String("latitude".into()))
            .and_then(Value::as_f64)
            .ok_or_else(|| ParseError::MissingField(format!("travel.points[{i}].latitude")))?;
        let lng = pm
            .get(Value::String("longitude".into()))
            .and_then(Value::as_f64)
            .ok_or_else(|| ParseError::MissingField(format!("travel.points[{i}].longitude")))?;
        points.push((lat, lng));
    }
    if points.len() < 2 {
        return Err(ParseError::InvalidValue {
            field: "travel.points".into(),
            reason: format!(
                "requires at least 2 waypoints, got {} (simctl location start 语义)",
                points.len()
            ),
        });
    }
    let speed_mps = map
        .get(Value::String("speed_mps".into()))
        .and_then(Value::as_f64);
    Ok(Step::Travel(crate::TravelArgs { points, speed_mps }))
}

// `setOrientation: <portrait|portraitUpsideDown|landscapeLeft|
// landscapeRight|landscape>`. The `landscape` alias maps to
// LandscapeLeft, matching maestro.
pub(crate) fn parse_set_orientation(v: &Value) -> Result<Step, ParseError> {
    let s = v.as_str().ok_or_else(|| ParseError::InvalidValue {
        field: "setOrientation".into(),
        reason: "expected a string literal".into(),
    })?;
    // Accept both camelCase (maestro doc) and UPPER_SNAKE_CASE
    // (community style) aliases. maestro CLI accepts both.
    let orientation = match s {
        "portrait" | "PORTRAIT" => smix_sdk::MaestroOrientation::Portrait,
        "portraitUpsideDown" | "PORTRAIT_UPSIDE_DOWN" => {
            smix_sdk::MaestroOrientation::PortraitUpsideDown
        }
        "landscapeLeft" | "LANDSCAPE_LEFT" => smix_sdk::MaestroOrientation::LandscapeLeft,
        "landscapeRight" | "LANDSCAPE_RIGHT" => smix_sdk::MaestroOrientation::LandscapeRight,
        "landscape" | "LANDSCAPE" => smix_sdk::MaestroOrientation::LandscapeLeft,
        other => {
            return Err(ParseError::InvalidValue {
                field: "setOrientation".into(),
                reason: format!(
                    "unknown orientation '{other}' — expected portrait | portraitUpsideDown | landscapeLeft | landscapeRight (alias: landscape)"
                ),
            });
        }
    };
    Ok(Step::SetOrientation(crate::SetOrientationArgs {
        orientation,
    }))
}

// `addMedia: <path>` (scalar) or `addMedia: [paths]` (array).
pub(crate) fn parse_add_media(v: &Value) -> Result<Step, ParseError> {
    let paths = match v {
        Value::String(s) => vec![s.clone()],
        Value::Sequence(seq) => seq
            .iter()
            .enumerate()
            .map(|(i, item)| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| ParseError::InvalidValue {
                        field: format!("addMedia[{i}]"),
                        reason: format!("expected string path, got {item:?}"),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "addMedia".into(),
                reason: format!("expected string or sequence of strings, got {other:?}"),
            });
        }
    };
    if paths.is_empty() {
        return Err(ParseError::InvalidValue {
            field: "addMedia".into(),
            reason: "expected at least one path".into(),
        });
    }
    Ok(Step::AddMedia(crate::AddMediaArgs { paths }))
}

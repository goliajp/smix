//! Where a text was read on the screen.

use serde::{Deserialize, Serialize};

use crate::{OkEnvelope, RunnerTransportError};

/// Normalized OCR bounding box returned by
/// [`crate::HttpRunnerClient::find_text_by_ocr`]. Coordinates are normalized to
/// `[0, 1]` in UIKit coord space (top-left origin, y-down). Apple Vision's
/// native bbox is bottom-left origin + y-up — the swift handler converts
/// before returning so all consumers see UIKit coords.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrFrame {
    /// Top-left x in `[0, 1]`.
    pub nx: f64,
    /// Top-left y in `[0, 1]`.
    pub ny: f64,
    /// Width in `[0, 1]`.
    pub w: f64,
    /// Height in `[0, 1]`.
    pub h: f64,
}

impl OcrFrame {
    /// Center x in `[0, 1]`.
    #[must_use]
    pub fn mid_x(&self) -> f64 {
        self.nx + self.w * 0.5
    }
    /// Center y in `[0, 1]`.
    #[must_use]
    pub fn mid_y(&self) -> f64 {
        self.ny + self.h * 0.5
    }
}

/// Where a text was read on the screen by
/// [`crate::HttpRunnerClient::find_text_by_ocr`].
///
/// A text read in several places is on the screen, and names no one place
/// to touch: the two questions have different answers, so the reading keeps
/// every place.
///
/// Since smix 27.0.0.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum OcrRead {
    /// No reading of the screen matched the text.
    #[default]
    Absent,
    /// One reading matched.
    At(OcrFrame),
    /// Two or more matched equally well, from the top of the screen down.
    Several(Vec<OcrFrame>),
}

impl OcrRead {
    /// Whether the text is on the screen, in one place or in several.
    #[must_use]
    pub fn is_seen(&self) -> bool {
        match self {
            OcrRead::Absent => false,
            OcrRead::At(_) | OcrRead::Several(_) => true,
        }
    }

    /// The place nearest the top of the screen.
    #[must_use]
    pub fn topmost(&self) -> Option<OcrFrame> {
        match self {
            OcrRead::Absent => None,
            OcrRead::At(frame) => Some(*frame),
            OcrRead::Several(frames) => frames.first().copied(),
        }
    }
}

impl From<Vec<OcrFrame>> for OcrRead {
    fn from(mut places: Vec<OcrFrame>) -> Self {
        places.sort_by(|a, b| a.ny.total_cmp(&b.ny).then(a.nx.total_cmp(&b.nx)));
        match places.as_slice() {
            [] => OcrRead::Absent,
            [one] => OcrRead::At(*one),
            _ => OcrRead::Several(places),
        }
    }
}

impl From<Option<OcrFrame>> for OcrRead {
    fn from(place: Option<OcrFrame>) -> Self {
        place.map_or(OcrRead::Absent, OcrRead::At)
    }
}

/// What a runner answers to `POST /find-text-by-ocr`.
#[derive(Deserialize)]
pub(crate) struct OcrAnswer {
    found: bool,
    frame: Option<[f64; 4]>,
    // set when the text was read in more than one place
    #[serde(default)]
    places: Vec<[f64; 4]>,
    // a platform with no text recognition refuses by name
    #[serde(flatten)]
    refusal: OkEnvelope,
}

impl OcrAnswer {
    /// Where the text was read, unless the runner refused to read.
    pub(crate) fn read(self, route: &str) -> Result<OcrRead, RunnerTransportError> {
        self.refusal.require_ok(route)?;
        if !self.found {
            return Ok(OcrRead::Absent);
        }
        let places = if self.places.is_empty() {
            self.frame.into_iter().collect()
        } else {
            self.places
        };
        let frame = |[nx, ny, w, h]: [f64; 4]| OcrFrame { nx, ny, w, h };
        Ok(places.into_iter().map(frame).collect::<Vec<_>>().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nowhere, one place, or every place, read top down.
    #[test]
    fn where_words_were_read_keeps_every_place() {
        let at = |ny| OcrFrame {
            nx: 0.25,
            ny,
            w: 0.5,
            h: 0.125,
        };
        let rows = [
            (r#"{"found":false,"frame":null}"#, OcrRead::Absent),
            (
                r#"{"found":true,"frame":[0.25,0.5,0.5,0.125]}"#,
                OcrRead::At(at(0.5)),
            ),
            (
                r#"{"found":true,"frame":null,"places":[[0.25,0.5,0.5,0.125],[0.25,0.0,0.5,0.125]]}"#,
                OcrRead::Several(vec![at(0.0), at(0.5)]),
            ),
        ];
        for (body, expected) in rows {
            let answer: OcrAnswer = serde_json::from_str(body).unwrap();
            assert_eq!(
                answer.read("/find-text-by-ocr").unwrap(),
                expected,
                "{body}"
            );
        }
    }
}

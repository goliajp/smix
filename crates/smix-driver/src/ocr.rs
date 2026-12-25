//! What a reading of the screen's text says to an act, which needs one
//! place, and to a look, which asks only whether the text is there.

use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_client::{OcrFrame, OcrRead};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::locate::Places;
use crate::poll::Budget;

/// The one place `text` was read, `None` when it was read nowhere.
///
/// # Errors
///
/// `Ambiguous` when it was read in several, naming how many and where: a
/// touch at one of them would be a guess nobody sees.
pub fn one_place(read: OcrRead, text: &str) -> Result<Option<OcrFrame>, ExpectationFailure> {
    let places = match read {
        OcrRead::Absent => return Ok(None),
        OcrRead::At(frame) => return Ok(Some(frame)),
        OcrRead::Several(places) => places,
    };
    let at: Vec<String> = places
        .iter()
        .map(|f| format!("({:.3}, {:.3})", f.mid_x(), f.mid_y()))
        .collect();
    Err(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::Ambiguous),
        message: format!(
            "OCR read \"{text}\" in {} places on screen, centred at {}, and this needs one",
            places.len(),
            at.join(", ")
        ),
        hint: Some(
            "write more of the line the text stands in, name the element by id, text or \
             label instead, or touch one of these places with a point"
                .into(),
        ),
        ..FailureInit::caused_by(FailureCode::Ambiguous.usual_cause())
    }))
}

/// Whether `text` is read on the screen, in one place or in several,
/// before `bound` is spent; zero is one look.
///
/// # Errors
///
/// A read of the screen that failed, at once.
pub async fn text_seen_for<P: Places + ?Sized>(
    p: &P,
    text: &str,
    locales: &[String],
    bound: Duration,
) -> Result<bool, ExpectationFailure> {
    let budget = Budget::new(bound);
    loop {
        let look = budget.look();
        if p.text_by_ocr(text, locales).await?.is_seen() {
            return Ok(true);
        }
        if budget.spent_by(look) {
            return Ok(false);
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

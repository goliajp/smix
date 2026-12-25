//! Finding and tapping text by OCR.

use crate::*;

impl App {
    /// Where text recognition reads `text` on the screen now: nowhere, in
    /// one place, or in several.
    pub async fn find_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<OcrRead, ExpectationFailure> {
        let locales_slice = smix_driver::ocr_locales(locales);
        self.driving()?
            .find_text_by_ocr(text, &locales_slice, smix_driver::OCR_RECOGNITION_LEVEL)
            .await
    }

    /// Find by OCR + tap at frame center via IOHID synthesize.
    /// Convenience for the common OCR fallback path (OCR keyword → tap).
    /// The text is looked for for `look_for`, zero being one read of the
    /// screen; `ElementNotFound` when no read finds it,
    /// `Ambiguous` when the last read finds it in more than one place.
    pub async fn tap_by_text_ocr(
        &self,
        text: &str,
        locales: &[String],
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let target = Selector::OcrText {
            ocr_text: text.to_string(),
            locales: locales.to_vec(),
            modifiers: Modifiers::default(),
        };
        let driver = self.driving()?;
        match smix_driver::locate_for(driver, &target, look_for).await {
            Ok((nx, ny)) => {
                self.ledger
                    .record_tap(now_ms(), Some(format!("tap_by_text_ocr text={text}")));
                driver.tap_at_norm_coord(nx, ny).await.map(|_| ())
            }
            Err(e) if e.code != FailureCode::ElementNotFound => Err(e),
            Err(_) => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("tap_by_text_ocr: OCR found no match for \"{text}\""),
                hint: Some(
                    "Apple Vision OCR returned 0 matching observations; check spelling \
                     / recognition language / surface contrast"
                        .into(),
                ),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })),
        }
    }
}

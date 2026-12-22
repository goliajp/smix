//! What the iOS driver reads off the screen besides the tree: a WebView's
//! script result and a text found by OCR.

use crate::*;
use smix_input::platform_refusal::{NAME_THE_ELEMENT, NO_TEXT_RECOGNITION};

impl IosDriver {
    /// Eval JS via the app-side WKWebView bridge. Direct HTTP POST to
    /// `127.0.0.1:28080/eval` (iOS sim shares host loopback) — does
    /// NOT use the XCUITest runner. Returns the parsed JS result as a
    /// JSON Value; surfaces bridge error / transport failure as
    /// DriverError.
    pub async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, ExpectationFailure> {
        self.runner
            .webview_eval(js)
            .await
            .map_err(|e| crate::runner_call_failure(format!("webview_eval: {e}"), None, &e))
    }

    /// `POST /find-text-by-ocr` passthru — Apple Vision OCR over the
    /// current XCUIScreen screenshot. Returns the matching text
    /// observation's bounding box (UIKit normalized) or `None`.
    pub async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        let e = match self
            .runner
            .find_text_by_ocr(text, locales, recognition_level)
            .await
        {
            Ok(found) => return Ok(found),
            Err(e) => e,
        };
        let failed = |e| {
            platform_refusal::told(
                e,
                "/find-text-by-ocr",
                (NO_TEXT_RECOGNITION, NAME_THE_ELEMENT),
                crate::transport_to_failure,
            )
        };
        Err(self.failed_as(e, failed).await)
    }
}

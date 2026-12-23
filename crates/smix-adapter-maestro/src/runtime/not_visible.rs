//! `extendedWaitUntil`'s two waits: for an element to show, which may
//! read the screen by OCR, and for one to go.

use std::time::Duration;

use smix_sdk::{ExpectationFailure, FailureCode, FailureInit, Selector};

use super::{Adapter, RunError, not_yet_is_unseen, text_was_seen, was_seen};
use crate::AppLike;
use smix_driver::absence::Look;

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// `notVisible`: wait for the element to go. One that is not there as
    /// the wait begins passes at once, and the run says it waited for
    /// nothing: a `notVisible` on an id no screen carries is a pause that
    /// does not pause.
    pub(super) async fn wait_until_gone(
        &self,
        selector: &Selector,
        timeout: Duration,
        warnings: &mut Vec<String>,
    ) -> Result<(), RunError> {
        let gone = self
            .app
            .absent(selector, timeout)
            .await
            .map_err(RunError::Sdk)?;
        if gone.first_read_look {
            warnings.push(format!(
                "extendedWaitUntil: {} was not on screen when the wait began, so this step waited for nothing. If it stands in for a pause, wait for what the pause is for instead: an element appearing (`visible:`), the screen settling (`waitForAnimationToEnd`), or a line in the app's log (`expect: {{ signal: ... }}`).",
                smix_sdk::describe_selector(selector)
            ));
        }
        Ok(())
    }

    /// extendedWaitUntil visible with OCR + Fallback dispatch: the tree
    /// resolver behind `App::wait_for` matches no `OcrText`, so a chain
    /// holding one would never make an OCR call.
    ///
    /// - `Fallback` chain — per poll iteration walk every sub-selector:
    ///   tree-resolvable ones (Id/Text/Label/Role/Anchor/AnchorRelative/
    ///   Focused/LocalizedText/Point) dispatch via `App::find`; OcrText
    ///   dispatches via `App::find_by_text_ocr`. First hit wins.
    ///   OCR members go LAST in each iteration so the cheap tree-based
    ///   layers get a chance first.
    /// - Standalone `OcrText` — poll `find_by_text_ocr` every 250 ms.
    /// - Anything else — delegate to `App::wait_for` unchanged.
    ///
    /// A flat 250 ms: an OCR look is a screenshot and a recognition pass.
    /// A timeout carries the per-layer trace — which layer missed how
    /// (`L1 id=btn-…: NOT_FOUND; L3 ocrText=Log in: NO_OCR_MATCH`).
    pub(super) async fn wait_for_visible_with_ocr(
        &mut self,
        selector: &Selector,
        timeout: Duration,
    ) -> Result<(), RunError> {
        use tokio::time::sleep;
        const POLL: Duration = Duration::from_millis(250);

        // no OcrText anywhere, a `Fallback` chain included: the driver's wait
        fn contains_ocr(sel: &Selector) -> bool {
            match sel {
                Selector::OcrText { .. } => true,
                Selector::Fallback { fallback } => fallback.iter().any(contains_ocr),
                _ => false,
            }
        }
        if !contains_ocr(selector) {
            self.app.wait_for(selector, timeout).await?;
            return Ok(());
        }

        let budget = smix_driver::poll::Budget::new(timeout);
        loop {
            let look = budget.look();
            // Fallback chain: try each sub-selector; return on first hit.
            if let Selector::Fallback { fallback } = selector {
                // Try tree-based sub-selectors first (cheaper). OcrText
                // last so tree hits pre-empt OCR cost.
                for sub in fallback.iter() {
                    if matches!(sub, Selector::OcrText { .. }) {
                        continue;
                    }
                    // one look each round: an unread screen is one more miss
                    // of this wait, not a wait of its own
                    let seen = self.app.look(sub).await.map(|l| l == Look::Seen);
                    if not_yet_is_unseen(was_seen(seen))? {
                        return Ok(());
                    }
                }
                for sub in fallback.iter() {
                    if let Selector::OcrText {
                        ocr_text, locales, ..
                    } = sub
                        && not_yet_is_unseen(text_was_seen(
                            self.app.find_by_text_ocr(ocr_text, locales).await,
                        ))?
                    {
                        return Ok(());
                    }
                }
            } else if let Selector::OcrText {
                ocr_text, locales, ..
            } = selector
            {
                // Standalone OCR waitFor.
                let eff_locales: Vec<String> = if locales.is_empty() {
                    vec![self.last_locale.clone()]
                } else {
                    locales.clone()
                };
                if not_yet_is_unseen(text_was_seen(
                    self.app.find_by_text_ocr(ocr_text, &eff_locales).await,
                ))? {
                    return Ok(());
                }
            }

            if budget.spent_by(look) {
                // Compose per-layer trace for the Fallback case;
                // singleton trace for standalone OcrText.
                let trace = if let Selector::Fallback { fallback } = selector {
                    fallback
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            format!("L{} {}: MISS", i + 1, smix_sdk::describe_selector(s))
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                } else {
                    format!("{}: MISS", smix_sdk::describe_selector(selector))
                };
                return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::Timeout),
                    message: format!(
                        "extendedWaitUntil.visible({}) timed out after {:?}",
                        smix_sdk::describe_selector(selector),
                        timeout
                    ),
                    selector: Some(selector.clone()),
                    hint: Some(format!(
                        "OCR-aware waitFor exhausted budget. Trace: [{trace}]. \
                         If the a11y tree is degraded (RN Fabric on iOS 26.5), \
                         consider adding `ocrText` last in a `fallback:` chain \
                         so smix falls through to Vision OCR; smix v1.0.22+ \
                         actually fires OCR in this path (pre-v1.0.22 silently \
                         skipped it)."
                    )),
                    ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
                })));
            }
            sleep(POLL).await;
        }
    }
}

//! Looking at a chain's layers once, and what a tool that saw one answers.

use crate::{ocr_locales_of, ocr_text_of};
use rmcp::model::{CallToolResult, ContentBlock};
use smix_driver::chain::{Ended, LayerFailed};
use smix_sdk::{App, ExpectationFailure, Selector};

/// Is any layer of a chain on screen, and which: the first one, read once.
///
/// Every layer goes through the same split the single-selector path
/// takes, because a layer may be an `ocrText` and that never matches in
/// the tree. Not iterating — handing the chain to `App::find` — is one
/// no instead of several tries, and it reads exactly like the thing not
/// being there. A read that fails names its layer.
pub async fn first_visible_layer(
    app: &App,
    layers: &[Selector],
) -> Result<Option<usize>, LayerFailed<ExpectationFailure>> {
    for (i, layer) in layers.iter().enumerate() {
        let seen = match ocr_text_of(layer) {
            Some(needle) => app
                .find_by_text_ocr(needle, ocr_locales_of(layer))
                .await
                .map(|frame| frame.is_some()),
            None => app.find(layer).await,
        }
        .map_err(|failure| LayerFailed { layer: i, failure })?;
        if seen {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// What a tool that saw a chain's layer answers: `said` as its text, and as
/// structured content `ended.fields()` (the chain's end under its one name)
/// together with `looked` (`lookedMs`, `lookedOnce`).
pub fn seen(
    said: impl AsRef<str>,
    ended: &Ended,
    looked: serde_json::Map<String, serde_json::Value>,
) -> CallToolResult {
    let mut fields = ended.fields();
    fields.extend(looked);
    let mut result = CallToolResult::success(vec![ContentBlock::text(said.as_ref())]);
    result.structured_content = Some(serde_json::Value::Object(fields));
    result
}

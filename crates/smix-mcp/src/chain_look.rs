//! Looking at a chain's layers once, and what a tool that saw one answers.

use crate::{ocr_locales_of, ocr_text_of};
use rmcp::model::{CallToolResult, ContentBlock};
use smix_driver::absence::{self, Look};
use smix_driver::chain::{Ended, LayerFailed};
use smix_sdk::{App, ExpectationFailure, Selector};
use std::sync::{Mutex, PoisonError};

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
            // one look a pass: the caller's own wait looks again
            None => app.look(layer).await.map(|l| l == Look::Seen),
        }
        .map_err(|failure| LayerFailed { layer: i, failure })?;
        if seen {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// One pass over a chain's layers, in order: tree layers by [`App::look`],
/// `ocrText` layers off the pixels, a sighting ending it, folded by
/// [`absence::chain`].
///
/// # Errors
/// A look's own failure.
pub async fn pass(app: &App, layers: &[Selector]) -> Result<Look, ExpectationFailure> {
    seen_in_pass(app, layers, &Mutex::new(None)).await
}

async fn seen_in_pass(
    app: &App,
    layers: &[Selector],
    seen: &Mutex<Option<usize>>,
) -> Result<Look, ExpectationFailure> {
    let mut looks = Vec::new();
    for (i, layer) in layers.iter().enumerate() {
        let look = match ocr_text_of(layer) {
            Some(needle) => app
                .find_by_text_ocr(needle, ocr_locales_of(layer))
                .await
                .map(|frame| Look::from_found(frame.is_some()))?,
            None => app.look(layer).await?,
        };
        if look == Look::Seen {
            *seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(i);
            return Ok(look);
        }
        looks.push(look);
    }
    Ok(absence::chain(looks))
}

/// Which layer of a chain is on screen now, if any: the first pass that
/// read the screen answers, and a pass that read a screen without the app
/// is made again for as long as an app takes to come back
/// ([`absence::now_with`]).
///
/// # Errors
/// `SCREEN_NOT_READ` when no pass read the app in that time, and a look's
/// own failure.
pub async fn visible_now(
    app: &App,
    sel: &Selector,
    layers: &[Selector],
) -> Result<Option<usize>, ExpectationFailure> {
    let seen = Mutex::new(None);
    let absent = absence::now_with(sel, || seen_in_pass(app, layers, &seen)).await?;
    Ok(if absent {
        None
    } else {
        *seen.lock().unwrap_or_else(PoisonError::into_inner)
    })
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

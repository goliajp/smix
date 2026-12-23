//! What a runner's non-success response body says.

use serde::Deserialize;

use crate::{KNOWN_UNAVAILABLE_CATEGORIES, RunnerTransportError};

/// Classify a non-2xx runner response body. When the body
/// carries `snapshot_unavailable` (bare shape) or the enriched
/// `{"ok":false,"error":"snapshot_unavailable","target":"...","reason":"..."}`
/// shape, lift it to a first-class
/// `RunnerTransportError::AppUnavailable` variant. Otherwise fall
/// through to the generic `NonSuccessStatus`.
pub(crate) fn classify_error_body(endpoint: &str, status: u16, body: &str) -> RunnerTransportError {
    if body.contains("snapshot_unavailable") {
        // Parse enriched body when present. Any parse miss falls back to
        // just the marker string — still surfaces useful hint upstream.
        #[derive(Deserialize)]
        struct Unavailable {
            #[serde(default)]
            target: Option<String>,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            hint: Option<String>,
        }
        let parsed: Option<Unavailable> = serde_json::from_str(body).ok();
        // The wire's `reason` field carries the kebab-case category
        // enum on newer runners and a free-form string on older ones.
        // Discriminate by matching against the known category values;
        // anything else falls through to the legacy `reason` slot.
        let parsed_reason = parsed.as_ref().and_then(|p| p.reason.clone());
        let (category, legacy_reason) = match parsed_reason.as_deref() {
            Some(r) if KNOWN_UNAVAILABLE_CATEGORIES.contains(&r) => {
                (parsed_reason.clone(), parsed_reason)
            }
            _ => (None, parsed_reason),
        };
        return RunnerTransportError::AppUnavailable {
            endpoint: endpoint.to_string(),
            target: parsed.as_ref().and_then(|p| p.target.clone()),
            reason: legacy_reason,
            category,
            hint: parsed.as_ref().and_then(|p| p.hint.clone()),
        };
    }
    RunnerTransportError::NonSuccessStatus {
        endpoint: endpoint.to_string(),
        status,
        body: error_body(body),
    }
}

/// The most of an unexplained body that is kept, in characters.
const KEPT: usize = 200;

/// Stands after a body that was cut, so a reader knows there was more.
const CUT: char = '…';

/// What of a non-success body to keep.
///
/// A body the runner wrote as `{"error", "message"}` is its explanation,
/// and the part that says what happened is at the end: cutting it at 200
/// characters turned "chunk 1 did not land … The field held \"\" and holds
/// \"…\"" into "… The field he". Anything else — an HTML error page, a
/// proxy's response — is kept to its first 200 characters, with `…` after
/// them when more than white space was left off: a body of JSON that ended
/// within them still parses.
pub fn error_body(body: &str) -> String {
    let structured = serde_json::from_str::<serde_json::Value>(body)
        .is_ok_and(|v| v.get("message").is_some_and(serde_json::Value::is_string));
    let end = body.char_indices().nth(KEPT).map(|(at, _)| at);
    match end {
        Some(end) if !structured => {
            let mut kept = body[..end].to_string();
            if !body[end..].trim().is_empty() {
                kept.push(CUT);
            }
            kept
        }
        _ => body.to_string(),
    }
}

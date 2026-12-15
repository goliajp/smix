//! Fill a field using the runner's read-back.

use super::{Failed, Look};
use serde_json::{Map, Value, json};
use smix_sdk::{App, ExpectationFailure, Selector, TypedAsk, TypedRead};
use std::time::Instant;

/// Fill a field found within the bound and return the runner's read.
pub async fn fill(
    app: &App,
    sel: &Selector,
    text: &str,
    ask: &TypedAsk,
    look: Look,
) -> Result<TypedRead, Failed> {
    let bound = look.bound();
    let start = Instant::now();
    app.fill_with(sel, text, ask, bound).await.map_err(|e| {
        let e = e.without_typed(text);
        let e = if ask.secret {
            let e = e.without_secret(text);
            match &ask.reads {
                Some(reads) => e.without_secret(reads),
                None => e,
            }
        } else {
            e
        };
        match error_data(&e) {
            Some(data) => Failed {
                code: rmcp::model::ErrorCode::INTERNAL_ERROR,
                said: e.message,
                looked: None,
                chain: None,
                typed: Some(data),
            },
            None => Failed::not_there(e, bound, start.elapsed()),
        }
    })
}

fn error_data(e: &ExpectationFailure) -> Option<Map<String, Value>> {
    let read = e.typed.as_ref()?;
    let mut data = Map::from_iter([
        ("ok".into(), json!(false)),
        ("verb".into(), json!("smix_fill")),
        ("cause".into(), json!(e.cause)),
        ("code".into(), json!(e.code)),
        ("readOutcome".into(), json!(read.read_outcome())),
        ("before".into(), json!(read.before())),
        ("after".into(), json!(read.remains().or(read.after()))),
    ]);
    if let Some(value) = read.read_value() {
        data.insert("read".into(), json!(value));
    }
    if let Some(focus) = read.focus_judged() {
        data.insert("focusJudged".into(), json!(focus));
    }
    Some(data)
}

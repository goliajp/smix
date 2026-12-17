//! Fill a field using the runner's read-back.

use super::{Failed, Look};
use serde_json::{Map, Value, json};
use smix_driver::Platform;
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
        // before anything is masked: the hint is made anew in this tool's words
        let e = smix_sdk::key_events_hint(e, Platform::Ios, "set forceKeyEvents");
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
        match (error_data(&e), e.typed.is_some()) {
            (Some(data), true) => Failed {
                code: rmcp::model::ErrorCode::INTERNAL_ERROR,
                said: e.message,
                looked: None,
                chain: None,
                typed: Some(data),
            },
            (data, _) => Failed {
                typed: data,
                ..Failed::not_there(e, bound, start.elapsed())
            },
        }
    })
}

/// What a failed fill says beside its message: what the field read, or
/// where the focus was when the runner refused to type.
fn error_data(e: &ExpectationFailure) -> Option<Map<String, Value>> {
    let mut data = Map::from_iter([
        ("ok".into(), json!(false)),
        ("verb".into(), json!("smix_fill")),
        ("cause".into(), json!(e.cause)),
        ("code".into(), json!(e.code)),
    ]);
    let Some(read) = e.typed.as_ref() else {
        data.insert("focus".into(), json!(e.focus.as_ref()?));
        return Some(data);
    };
    data.extend([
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

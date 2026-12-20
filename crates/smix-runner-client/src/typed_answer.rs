//! What a runner answers to typing into or clearing a field, every key as
//! it may or may not be there: the host reads it once, in the driver.

use serde::{Deserialize, Serialize};

pub use smix_runner_wire::typed::FocusedSaid;

use crate::RunnerTransportError;
use crate::client::PerRequest;

/// One answer of iOS `/fill`, `/clear`, either runner's `/input-text`, or
/// Android `/clear-text`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedAnswer {
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub saw: Option<String>,
    #[serde(default)]
    pub read_outcome: Option<String>,
    #[serde(default)]
    pub unread_because: Option<String>,
    #[serde(default)]
    pub masked: Option<bool>,
    #[serde(default)]
    pub identified_by: Option<String>,
    #[serde(default)]
    pub typed_length: Option<usize>,
    #[serde(default)]
    pub before_length: Option<usize>,
    #[serde(default)]
    pub held_length: Option<usize>,
    #[serde(default)]
    pub held_text: Option<String>,
    #[serde(default)]
    pub previous_length: Option<usize>,
    #[serde(default)]
    pub previous_text: Option<String>,
    #[serde(default)]
    pub remains_length: Option<usize>,
    #[serde(default)]
    pub remains_text: Option<String>,
    #[serde(default)]
    pub clears: Option<u32>,
    #[serde(default)]
    pub last_read_length: Option<usize>,
    /// The count `/clear-text` gives of what the field held after it. An
    /// older Android `/input-text` wrote the field's text under this key,
    /// which is no count.
    #[serde(default, deserialize_with = "count_only")]
    pub held: Option<i64>,
    #[serde(default)]
    pub focus_judged: Option<String>,
    #[serde(default)]
    pub focused: Option<FocusedSaid>,
    #[serde(default)]
    pub tapped_takes_text: Option<bool>,
    /// `false` when no node of the runner's view carried what was tapped.
    #[serde(default)]
    pub tapped_seen: Option<bool>,
    /// `true` when more than one element carries the name that was tapped
    /// and the place of the tap did not choose the focused one.
    #[serde(default)]
    pub shared_name: Option<bool>,
    /// `afterTap` when the tap reached no field and the focus came after it
    /// to a field that is not where the tap was.
    #[serde(default)]
    pub focus_arrived: Option<String>,
    /// How many chunks of the text had gone out when typing stopped.
    #[serde(default)]
    pub chunks_sent: Option<u32>,
    /// How many delete keys `/clear-text` sent.
    #[serde(default)]
    pub deletes: Option<u32>,
    /// Where the field Android's `/clear-text` emptied is after it: x, y,
    /// width, height, each a share of the screen.
    #[serde(default)]
    pub cleared_rect: Option<[f64; 4]>,
    #[serde(default)]
    pub waited_ms: Option<u64>,
}

/// A field a clear left full.
pub const FIELD_NOT_EMPTY: &str = "field_not_empty";
/// A focus seen outside what was tapped.
pub const FOCUS_NOT_IN_TARGET: &str = "focus_not_in_target";
/// No element was seen holding the focus, or the look could not be made.
pub const FOCUS_NOT_SEEN: &str = "focus_not_seen";
/// No field that takes text held the focus.
pub const NO_FOCUSED_FIELD: &str = "no_focused_field";
/// The focus left the field once something had been sent.
pub const FOCUS_LEFT: &str = "focus_left";
/// The field went away once something had been sent.
pub const FIELD_LEFT: &str = "field_left";

impl TypedAnswer {
    /// The answer of a runner that read the field: `readOutcome` is there.
    pub fn read(&self) -> bool {
        self.read_outcome.is_some()
    }
}

/// The keys a typed request carries for the caller's ask and the element
/// tapped. `tapped` and `focusBoundMs` are built here together, so neither
/// is ever sent without the other.
#[derive(Serialize)]
pub(crate) struct AskKeys<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    reads: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    secret: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tapped: Option<&'a smix_runner_wire::typed::Tapped>,
    #[serde(rename = "focusBoundMs", skip_serializing_if = "Option::is_none")]
    focus_bound_ms: Option<u64>,
    /// the number the tap that focused the field answered for what it noted
    #[serde(rename = "fieldNote", skip_serializing_if = "Option::is_none")]
    field_note: Option<u64>,
    /// a header, not a key of the body
    #[serde(skip)]
    key_events: bool,
}

impl<'a> AskKeys<'a> {
    pub(crate) fn of(
        ask: &'a smix_runner_wire::typed::TypedAsk,
        tapped: Option<&'a smix_runner_wire::typed::Tapped>,
        focus: std::time::Duration,
    ) -> Self {
        AskKeys {
            reads: ask.reads.as_deref(),
            secret: ask.secret,
            tapped,
            focus_bound_ms: tapped.map(|_| crate::paced_fill::whole_ms(focus)),
            field_note: None,
            key_events: ask.key_events,
        }
    }

    /// The same keys, sending back the number a tap answered for what it
    /// noted under its point.
    pub(crate) fn noted(self, field_note: Option<u64>) -> Self {
        AskKeys { field_note, ..self }
    }

    /// Whether the caller said the text is a secret.
    pub(crate) fn secret(&self) -> bool {
        self.secret
    }

    /// What this ask changes about how its request is sent.
    pub(crate) fn per_request(&self) -> PerRequest {
        PerRequest {
            secret: self.secret,
            key_events: self.key_events,
        }
    }

    /// What the caller says a rewriting field will hold.
    pub(crate) fn expected(&self) -> Option<&'a str> {
        self.reads
    }

    /// What the focus bound adds to a wait that does not already hold it.
    pub(crate) fn focus_bound(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.focus_bound_ms.unwrap_or(0))
    }
}

/// Said in the place of what a runner said about a text the caller
/// declared a secret.
pub const LEFT_OUT: &str = "what the runner said is left out, since the text typed is a secret";

/// The refusals a runner gives before any key is sent. They say what held
/// the focus or which route is missing, and quote no field.
const BEFORE_ANY_KEY: [&str; 2] = ["not_found", "not_implemented"];

/// `e` for a text declared a secret, without the runner's own sentences: a
/// runner older than `secret` quotes the text and what the field held, and
/// a held text that is a piece of the secret, or is in another case, is
/// not found by masking the secret. The error's word and the counts stay.
pub(crate) fn without_runner_text(e: RunnerTransportError, secret: bool) -> RunnerTransportError {
    match e {
        RunnerTransportError::NonSuccessStatus {
            endpoint,
            status,
            body,
        } if secret => RunnerTransportError::NonSuccessStatus {
            endpoint,
            status,
            body: word_and_counts(body),
        },
        RunnerTransportError::AppUnavailable {
            endpoint, category, ..
        } if secret => RunnerTransportError::AppUnavailable {
            endpoint,
            target: None,
            reason: category.clone(),
            category,
            hint: None,
        },
        other => other,
    }
}

fn word_and_counts(body: String) -> String {
    use serde_json::Value;
    let before_any_key = BEFORE_ANY_KEY
        .iter()
        .any(|word| body.contains(&format!(r#""error":"{word}""#)));
    if body.is_empty() || before_any_key {
        return body;
    }
    let Ok(Value::Object(mut keys)) = serde_json::from_str(&body) else {
        return LEFT_OUT.to_string();
    };
    keys.retain(|key, value| match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => true,
        Value::String(_) => key == "error" || key == "status",
        Value::Array(_) | Value::Object(_) => false,
    });
    keys.insert("message".to_string(), LEFT_OUT.into());
    Value::Object(keys).to_string()
}

fn count_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_i64())
}

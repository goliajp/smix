use crate::*;

/// Arguments for [`Step::WebViewEval`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebViewEvalArgs {
    /// JS expression to evaluate (`document.querySelector(...)...` etc).
    pub js: String,
    /// Optional expected JSON value. If set + matches, step OK; if
    /// set + mismatches, step fails with assertion error. None = just
    /// eval and discard.
    pub assert_eq: Option<serde_json::Value>,
}

/// Arguments for [`Step::InputTextInto`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputTextIntoArgs {
    /// The field to fill.
    pub selector: Selector,
    /// What to type.
    pub text: String,
    /// The text the field is expected to read back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
}

/// Arguments for [`Step::SetText`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetTextArgs {
    /// The field, or `None` for whatever holds focus.
    pub selector: Option<Selector>,
    /// What to put in.
    pub text: String,
    /// The text the field is expected to read back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
}

/// Arguments for [`Step::InputSecret`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InputSecretArgs {
    /// The field, or `None` for whatever holds focus.
    pub selector: Option<Selector>,
    /// The environment variable holding the value (`--env` first,
    /// then the process environment).
    pub env: String,
    /// The environment variable holding the expected reading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads_secret: Option<String>,
    /// `method: setText`: put it in without the keyboard.
    pub set: bool,
}

/// Arguments for [`Step::PasteText`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PasteTextArgs {
    /// `None` = read clipboard, `Some(s)` = set clipboard + fill `s`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The text the field is expected to read back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
}

/// Arguments for [`Step::CopyTextFrom`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopyTextFromArgs {
    /// Selector picking the text-bearing element.
    pub selector: Selector,
}

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The key a result says its [`ReadOutcome`] under, on every surface: a
/// command's `--json`, a tool's result and error data, a flow's step.
pub const READ_OUTCOME: &str = "readOutcome";

/// The key of the [`ReadValue`] read where it differs from what was asked.
pub const READ: &str = "read";

/// The key of the last two reads of a value still changing at the bound.
pub const LAST_READS: &str = "lastReads";

/// What a read-back could establish about the requested change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadOutcome {
    /// Read back as asked.
    Matched,
    /// Read back a judgeable value different from what was asked.
    Differs,
    /// No judgeable value was read.
    Unread,
}

/// The value read back, in the form a result prints it under `read`,
/// in a `misses` row, or in `lastReads`. It is never a sentence or null.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReadValue(Value);

impl ReadValue {
    /// A state's name, as the wire or the result's `after` spells it.
    pub fn word(word: impl Into<String>) -> Self {
        Self(Value::String(word.into()))
    }

    /// Whether the thing looked for is there.
    pub fn flag(there: bool) -> Self {
        Self(Value::Bool(there))
    }

    /// A non-null JSON reading, such as what a result's `after` holds
    /// for the same thing, an object naming the things read, or a count.
    ///
    /// Pass a judgeable value here. When no value could be read, use an
    /// unread outcome. An object may contain null for an absent part of
    /// a reading.
    pub fn of(json: Value) -> Self {
        Self(json)
    }

    /// The character count of a masking field or a declared secret.
    pub fn chars(count: usize) -> Self {
        Self(json!({ "chars": count }))
    }

    /// The reading in its JSON form.
    pub fn json(&self) -> &Value {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_value_serializes_as_its_json() {
        assert_eq!(
            serde_json::to_string(&ReadValue::word("on")).unwrap(),
            r#""on""#
        );
        assert_eq!(
            serde_json::to_string(&ReadValue::flag(true)).unwrap(),
            "true"
        );
        assert_eq!(
            serde_json::to_string(&ReadValue::chars(3)).unwrap(),
            r#"{"chars":3}"#
        );
        assert_eq!(
            serde_json::to_string(&ReadValue::of(json!({ "resumed": null }))).unwrap(),
            r#"{"resumed":null}"#
        );
    }

    #[test]
    fn an_outcome_serializes_as_its_lowercase_name() {
        assert_eq!(
            serde_json::to_string(&ReadOutcome::Matched).unwrap(),
            r#""matched""#
        );
        assert_eq!(
            serde_json::to_string(&ReadOutcome::Differs).unwrap(),
            r#""differs""#
        );
        assert_eq!(
            serde_json::to_string(&ReadOutcome::Unread).unwrap(),
            r#""unread""#
        );
    }
}

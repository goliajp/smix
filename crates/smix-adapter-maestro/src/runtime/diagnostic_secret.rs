use super::{Adapter, AppLike};
use serde::Serialize;
use serde_json::Value;

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// Serialize debug output with secrets concealed inside string values.
    pub(super) fn scrubbed_json(&self, diagnostic: &impl Serialize) -> serde_json::Result<String> {
        if self.secrets.is_empty() {
            return serde_json::to_string_pretty(diagnostic);
        }
        let mut value = serde_json::to_value(diagnostic)?;
        scrub(&mut value, &self.secrets);
        serde_json::to_string_pretty(&value)
    }
}

fn scrub(value: &mut Value, secrets: &[String]) {
    match value {
        Value::String(text) => {
            for secret in secrets {
                *text = smix_sdk::mask_declared_field(text, secret);
            }
        }
        Value::Array(items) => {
            for item in items {
                scrub(item, secrets);
            }
        }
        Value::Object(fields) => {
            for item in fields.values_mut() {
                scrub(item, secrets);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_secrets_in_diagnostics_keeps_json_primitives_and_escapes() {
        let mut value = serde_json::json!({
            "TRUE": true, "ready": false, "note": null, "attempt": 2,
            "nested": ["seen TrUe", {"line": "A string\nA quoted \"TRUE\"", "crumb": "N"},
                {"piece": "UnTER2", "quoted": "seen \"UnTER2\""}],
        });
        scrub(&mut value, &["TRUE".into(), "N".into(), "hunter2".into()]);
        let written = serde_json::to_string_pretty(&value).unwrap();
        let recovered: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(
            recovered,
            serde_json::json!({
                "TRUE": true, "ready": false, "note": null, "attempt": 2,
                "nested": ["seen ***", {"line": "A string\nA quoted \"***\"", "crumb": "***"},
                    {"piece": "***", "quoted": "seen \"***\""}],
            })
        );
    }
}

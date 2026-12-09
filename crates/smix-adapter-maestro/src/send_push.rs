//! `sendPush`: a notification delivered to the app under test.
//!
//! ```yaml
//! - sendPush:
//!     title: Order shipped
//!     body: Your parcel is on its way
//!     data: { route: detail }      # the payload's other keys, for the app
//! - sendPush: { payload: push/order.apns }   # an APNs payload, relative to the flow
//! ```
//!
//! `via:` names a delivery other than that one. The only name is `fcm`,
//! which smix cannot make, so it is refused rather than delivered the
//! usual way in its place.
//!
//! iOS hands the payload to `simctl push`. Android has no local push
//! service to hand it to, so smix sends the app an explicit broadcast and
//! the app's debug build posts the notification itself (see the guide).

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_norway::{Mapping, Value};

use crate::{ParseError, Step};

/// What a `sendPush` step delivers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PushPayload {
    /// Spelled in the flow: the alert's title and body, and keys of the
    /// app's own that go beside `aps`.
    Alert {
        /// The alert's title.
        title: String,
        /// The alert's body; empty when the flow gives none.
        #[serde(default)]
        body: String,
        /// The app's own keys, beside `aps`.
        #[serde(default)]
        data: serde_json::Map<String, serde_json::Value>,
    },
    /// An APNs payload file, as `simctl push` takes one.
    File(String),
}

pub(crate) fn parse(v: &Value) -> Result<Step, ParseError> {
    let invalid = |reason: String| ParseError::InvalidValue {
        field: "sendPush".into(),
        reason,
    };
    let map: &Mapping = v.as_mapping().ok_or_else(|| {
        invalid(format!(
            "expected `{{ title: …, body: …, data: … }}` or `{{ payload: <file> }}`, got {v:?}"
        ))
    })?;
    let text = |k: &str| {
        map.get(Value::String(k.into()))
            .map(|v| v.as_str().map(str::to_string))
    };
    match text("via").map(|via| via.unwrap_or_default()).as_deref() {
        None => {}
        Some("fcm") => {
            return Err(invalid(format!(
                "`via: fcm`: {}",
                smix_sdk::android_fcm::NO_FCM_DELIVERY
            )));
        }
        Some(other) => {
            return Err(invalid(format!(
                "`via: {other}` names no delivery; the one name is `fcm`, and leaving `via:` \
                 out delivers the notification the usual way"
            )));
        }
    }
    if let Some(file) = text("payload") {
        if ["title", "body", "data"]
            .iter()
            .any(|k| map.contains_key(Value::String((*k).into())))
        {
            return Err(invalid(
                "`payload:` is the whole notification; it does not take `title`, `body` or `data` \
                 beside it"
                    .into(),
            ));
        }
        let file = file
            .filter(|f| !f.is_empty())
            .ok_or_else(|| invalid("`payload:` is a file path".into()))?;
        return Ok(Step::SendPush(PushPayload::File(file)));
    }
    let title = text("title")
        .flatten()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| invalid("a notification needs a `title:` (or a `payload:` file)".into()))?;
    let body = match text("body") {
        None => String::new(),
        Some(b) => b.ok_or_else(|| invalid("`body:` is text".into()))?,
    };
    let data = match map.get(Value::String("data".into())) {
        None => serde_json::Map::new(),
        Some(d @ Value::Mapping(_)) => match serde_json::to_value(d) {
            Ok(serde_json::Value::Object(o)) => o,
            _ => return Err(invalid("`data:` must be a mapping with string keys".into())),
        },
        Some(other) => return Err(invalid(format!("`data:` is a mapping, got {other:?}"))),
    };
    if data.contains_key("aps") {
        return Err(invalid(
            "`data:` holds the app's own keys; `aps` is built from `title` and `body`".into(),
        ));
    }
    Ok(Step::SendPush(PushPayload::Alert { title, body, data }))
}

impl PushPayload {
    /// The payload as `simctl push` takes it, read from `base` for a file.
    pub(crate) fn apns_value(&self, base: &Path) -> Result<serde_json::Value, String> {
        match self {
            PushPayload::Alert { title, body, data } => {
                let mut root = data.clone();
                root.insert(
                    "aps".into(),
                    serde_json::json!({ "alert": { "title": title, "body": body } }),
                );
                Ok(serde_json::Value::Object(root))
            }
            PushPayload::File(f) => {
                let path = base.join(f);
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("sendPush: cannot read {}: {e}", path.display()))?;
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(serde_json::Value::Object(o)) if o.contains_key("aps") => Ok(o.into()),
                    Ok(_) => Err(format!(
                        "sendPush: {} is not an APNs payload: it needs an `aps` object",
                        path.display()
                    )),
                    Err(e) => Err(format!("sendPush: {} is not JSON: {e}", path.display())),
                }
            }
        }
    }

    /// How the run record names it.
    pub(crate) fn summary(&self) -> String {
        match self {
            PushPayload::Alert { title, .. } => format!("sendPush \"{title}\""),
            PushPayload::File(f) => format!("sendPush {f}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(s: &str) -> Result<Step, ParseError> {
        parse(&serde_norway::from_str::<Value>(s).unwrap())
    }

    #[test]
    fn an_alert_puts_its_data_beside_aps() {
        let Step::SendPush(p) =
            step("{ title: Order shipped, body: On its way, data: { route: detail, n: 2 } }")
                .unwrap()
        else {
            panic!()
        };
        let json = p.apns_value(Path::new(".")).unwrap();
        assert_eq!(json["aps"]["alert"]["title"], "Order shipped");
        assert_eq!(json["aps"]["alert"]["body"], "On its way");
        assert_eq!(json["route"], "detail");
        assert_eq!(json["n"], 2);
    }

    #[test]
    fn a_notification_needs_a_title_or_a_file_and_not_both() {
        assert!(
            step("{ body: no title }")
                .unwrap_err()
                .to_string()
                .contains("title")
        );
        assert!(
            step("{ payload: a.apns, title: x }")
                .unwrap_err()
                .to_string()
                .contains("whole notification")
        );
        assert!(
            step("{ title: x, data: [1] }")
                .unwrap_err()
                .to_string()
                .contains("mapping")
        );
        assert!(
            step("{ title: x, data: { aps: 1 } }")
                .unwrap_err()
                .to_string()
                .contains("aps")
        );
    }

    /// `via:` is a key the step knows, and the one delivery it names is
    /// refused by name with the sentence the command line gives.
    #[test]
    fn a_delivery_smix_cannot_make_is_refused_by_name() {
        for flow in ["{ title: x, via: fcm }", "{ payload: a.apns, via: fcm }"] {
            let said = step(flow).unwrap_err().to_string();
            assert!(said.contains("`via: fcm`"), "{said}");
            assert!(
                said.contains(smix_sdk::android_fcm::NO_FCM_DELIVERY),
                "{said}"
            );
        }
        let said = step("{ title: x, via: apns }").unwrap_err().to_string();
        assert!(said.contains("`via: apns` names no delivery"), "{said}");
        assert!(matches!(step("{ title: x }"), Ok(Step::SendPush(_))));
    }

    #[test]
    fn a_file_must_be_an_apns_payload() {
        let dir = std::env::temp_dir().join(format!("smix-send-push-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ok.apns"), r#"{"aps":{"alert":"hi"},"route":"x"}"#).unwrap();
        std::fs::write(dir.join("bad.apns"), r#"{"route":"x"}"#).unwrap();
        let ok = PushPayload::File("ok.apns".into())
            .apns_value(&dir)
            .unwrap();
        assert_eq!(ok["route"], "x");
        let bad = PushPayload::File("bad.apns".into())
            .apns_value(&dir)
            .unwrap_err();
        assert!(bad.contains("needs an `aps` object"), "{bad}");
        let missing = PushPayload::File("none.apns".into())
            .apns_value(&dir)
            .unwrap_err();
        assert!(missing.contains("cannot read"), "{missing}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

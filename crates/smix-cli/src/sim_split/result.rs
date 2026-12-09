//! What `smix sim split` says it changed: how the screen was shared before
//! and how the tasks read afterwards.

use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};

type Object = serde_json::Map<String, serde_json::Value>;

/// The screen read before and after, and whether it reads as asked.
pub(super) struct Said {
    pub(super) before: Object,
    /// `None` when the tasks did not read as asked: `verified` says what
    /// was read instead.
    pub(super) after: Option<Object>,
    pub(super) verified: Verified,
}

impl Said {
    /// The change was sent and the tasks do not read as asked.
    pub(super) fn unread(before: Object, why: String) -> Self {
        Self {
            before,
            after: None,
            verified: Verified::No(why),
        }
    }

    pub(super) fn result(self, device: Device) -> Outcome {
        let result = changes::SIM_SPLIT
            .done(Some(device), self.verified)
            .before(&self.before);
        match self.after {
            Some(after) => result.after(&after),
            None => result,
        }
    }
}

/// One app fills the screen, whichever it is.
pub(super) fn unsplit() -> Object {
    fields!({ "split": false })
}

/// Two apps share the screen, the primary taking `share` of it.
pub(super) fn split(primary: &str, secondary: &str, share: f64) -> Object {
    fields!({
        "split": true,
        "primary": primary,
        "secondary": secondary,
        "primaryShare": (share * 100.0).round() / 100.0,
    })
}

/// The split has ended and `package` fills the screen.
pub(super) fn filled_by(package: &str) -> Object {
    fields!({ "split": false, "fills": package })
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    fn device() -> Device {
        Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        }
    }

    #[test]
    fn a_split_that_does_not_read_as_asked_has_no_after() {
        let said = Said::unread(unsplit(), "emulator-5998 did not split".into());
        let got = serde_json::to_value(said.result(device())).expect("a result serializes");
        assert_eq!(
            got,
            serde_json::json!({
                "ok": true,
                "device": { "id": "emulator-5998", "kind": "emulator" },
                "verb": "sim split",
                "before": { "split": false },
                "after": null,
                "verified": false,
                "why": "emulator-5998 did not split",
            })
        );
    }

    #[test]
    fn the_share_read_is_carried_to_two_places() {
        let said = Said {
            before: unsplit(),
            after: Some(split("a.b", "c.d", 0.326_171_875)),
            verified: Verified::read_in_a_test(),
        };
        let got = serde_json::to_value(said.result(device())).expect("a result serializes");
        assert_eq!(got["verified"], true);
        assert_eq!(
            got["after"],
            serde_json::json!({
                "split": true, "primary": "a.b", "secondary": "c.d", "primaryShare": 0.33,
            })
        );
        assert_eq!(
            filled_by("a.b"),
            fields!({ "split": false, "fills": "a.b" })
        );
    }
}

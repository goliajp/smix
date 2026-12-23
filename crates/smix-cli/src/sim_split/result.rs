//! What `smix sim split` says it changed: how the screen was shared before
//! and how the tasks read afterwards.

use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};

use smix_driver::looked::Unverified;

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
    pub(super) fn not_split(before: Object, not: Unverified) -> Self {
        Self {
            before,
            after: None,
            verified: not.into(),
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
    use smix_error::Cause;
    use smix_runner_wire::ReadValue;
    use smix_simctl::registry::DeviceKind;

    fn device() -> Device {
        Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        }
    }

    /// Every state the screen is read in before and after, with shares a
    /// screen of no width would give, read as asked or not.
    #[test]
    fn every_split_and_every_exit_ends_in_a_result_whatever_the_tasks_read() {
        use crate::outcome::held::{devices, held};
        const SHARES: [f64; 4] = [0.326_171_875, 0.0, f64::NAN, f64::INFINITY];
        let screens = || {
            let mut screens = vec![unsplit(), filled_by("a.b"), filled_by("")];
            screens.extend(SHARES.map(|share| split("a.b", "c.d", share)));
            screens.push(split("", "", 0.5));
            screens
        };
        let verdicts = [
            Verified::read_in_a_test(),
            Verified::differs(
                Cause::Device,
                ReadValue::of(serde_json::json!({ "split": false })),
                "emulator-5998 did not split",
            ),
            Verified::unread(String::new()),
        ];
        let (mut built, mut as_asked) = (0, 0);
        let mut seen = std::collections::BTreeMap::new();
        for device in devices() {
            for before in screens() {
                for after in screens().into_iter().map(Some).chain([None]) {
                    for verified in &verdicts {
                        // a verdict added to the enum stops this compiling
                        match verified {
                            Verified::Matched(_) | Verified::Unread(_) | Verified::Differs(_) => {}
                        }
                        let yes = matches!(verified, Verified::Matched(_));
                        let at = format!("{device:?} {before:?} {after:?} {verified:?}");
                        let said = Said {
                            before: before.clone(),
                            after: after.clone(),
                            verified: verified.clone(),
                        };
                        let device = device.clone();
                        let outcome = held("sim split", yes, &at, || said.result(device));
                        *seen.entry(outcome).or_insert(0) += 1;
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
        assert_eq!(screens().len(), 8);
        assert_eq!(built, 4 * 8 * 9 * 3);
        assert_eq!(as_asked, 4 * 8 * 9);
        assert!(seen.contains_key(&Some("differs")), "{seen:?}");
        assert!(seen.contains_key(&Some("matched")), "{seen:?}");
    }

    #[test]
    fn a_split_that_does_not_read_as_asked_has_no_after() {
        let said = Said::not_split(
            unsplit(),
            Unverified::differs(
                Cause::Device,
                ReadValue::of(serde_json::json!({ "split": false })),
                "emulator-5998 did not split",
            ),
        );
        let got = serde_json::to_value(said.result(device())).expect("a result serializes");
        assert_eq!(
            got,
            serde_json::json!({
                "ok": false,
                "cause": "device",
                "device": { "id": "emulator-5998", "kind": "emulator" },
                "verb": "sim split",
                "before": { "split": false },
                "after": null,
                "verified": false,
                "why": "emulator-5998 did not split",
                "readOutcome": "differs",
                "read": { "split": false },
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

//! What `smix sim notification tap` read after it touched a notification,
//! and what that read is worth.

use crate::outcome::{Verified, changes, fields, looked};

use serde_json::json;
use smix_error::FailureCode;
use smix_runner_wire::ReadValue;

type Object = serde_json::Map<String, serde_json::Value>;

/// A notification that was touched, and the read made afterwards.
#[derive(Debug)]
pub(super) struct Opened {
    pub(super) title: String,
    pub(super) read: Read,
    /// How long the app in front was read until it stayed, where it was.
    pub(super) looked: Option<std::time::Duration>,
}

/// The read made after the touch.
#[derive(Debug)]
pub(super) enum Read {
    /// iOS: the notification is no longer among the app's delivered ones.
    /// Nothing says which app is in front on a simulator.
    LeftTheDeliveredList,
    /// Android: the package `adb dumpsys activity` names as resumed at the
    /// last look after the tap had seen the notification opened, and
    /// whether the app stayed the one it named.
    Front(Result<(Option<String>, looked::Stayed), String>),
}

/// Whether the read shows the notification opened, and what it carried.
fn verdict(opened: &Opened, app: &str) -> (Verified, Object) {
    let title = &opened.title;
    match &opened.read {
        Read::LeftTheDeliveredList => (
            Verified::read_as_asked(&opened.read),
            fields!({ "opened": title, "readThrough": "the app's delivered notifications" }),
        ),
        Read::Front(Ok((front, looked::Stayed::Stayed))) => (
            Verified::read_as_asked(front),
            fields!({ "opened": title, "front": front, "readThrough": "adb dumpsys activity" }),
        ),
        Read::Front(Ok((front, looked::Stayed::Lost(lost)))) => {
            let words = looked::and_did_not_stay(
                format_args!(
                    "the notification was touched and left the shade, and adb dumpsys activity \
                     said {app} was resumed"
                ),
                *lost,
                match front {
                    Some(front) => format!("{front} is resumed"),
                    None => "it names no resumed activity".to_string(),
                },
            );
            let verified = match front {
                Some(front) => Verified::differs(
                    FailureCode::AppNotInForeground.usual_cause(),
                    ReadValue::of(json!({"front": front})),
                    words,
                ),
                None => Verified::unread(words),
            };
            (verified, fields!({ "opened": title, "front": front }))
        }
        Read::Front(Ok((Some(front), looked::Stayed::Never))) => (
            Verified::differs(
                FailureCode::AppNotInForeground.usual_cause(),
                ReadValue::of(json!({"front": front})),
                looked::for_the_bound(format_args!(
                    "the notification was touched and left the shade, and adb dumpsys activity \
                     says {front} is resumed, not {app},"
                )),
            ),
            fields!({ "opened": title, "front": front }),
        ),
        Read::Front(Ok((None, looked::Stayed::Never))) => (
            Verified::unread(looked::for_the_bound(format_args!(
                "the notification was touched and left the shade, and adb dumpsys activity \
                 names no resumed activity, so {app} was not read as in front,"
            ))),
            fields!({ "opened": title, "front": null }),
        ),
        Read::Front(Err(e)) => (
            Verified::unread(format!(
                "the notification was touched and left the shade; the read of the app in \
                 front failed: {e}"
            )),
            fields!({ "opened": title }),
        ),
    }
}

impl Opened {
    /// Say the notification was opened, with what the read found.
    pub(super) fn say(&self, device_ref: &str, id: &str, app: &str) {
        println!("opened: {id} {app} {:?}", self.title);
        self.result(crate::sim_read_back::device(device_ref, id), app)
            .print();
    }

    fn result(&self, device: Option<crate::outcome::Device>, app: &str) -> crate::outcome::Outcome {
        let (verified, after) = verdict(self, app);
        changes::SIM_NOTIFICATION_TAP
            .done(device, verified)
            .after(&after)
            .looked(self.looked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use looked::Stayed;

    const APP: &str = "com.example.app";

    fn front(package: &str, stayed: Stayed) -> Read {
        Read::Front(Ok((Some(package.into()), stayed)))
    }

    /// Every read a touched notification is followed by, for a titled
    /// notification and one without a title, on every kind of device.
    #[test]
    fn every_touched_notification_ends_in_a_result_whatever_was_read() {
        use crate::outcome::held::{devices, held};
        let reads = || {
            let reads = [
                (Read::LeftTheDeliveredList, true),
                (front(APP, Stayed::Stayed), true),
                (front("com.example.other", Stayed::Never), false),
                (front("com.example.other", Stayed::Lost(1)), false),
                (front("", Stayed::Never), false),
                (Read::Front(Ok((None, Stayed::Never))), false),
                (Read::Front(Ok((None, Stayed::Lost(2)))), false),
                (Read::Front(Err("device offline".into())), false),
            ];
            for (read, _) in &reads {
                // a read added to the enum stops this compiling
                match read {
                    Read::LeftTheDeliveredList | Read::Front(_) => {}
                }
            }
            reads
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices().into_iter().map(Some).chain([None]) {
            for title in ["Order shipped", ""] {
                for (read, yes) in reads() {
                    let opened = Opened {
                        title: title.into(),
                        read,
                        looked: None,
                    };
                    let at = format!("{device:?} {opened:?}");
                    let device = device.clone();
                    held("sim notification tap", yes, &at, || {
                        opened.result(device, APP)
                    });
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(built, 5 * 2 * 8);
        assert_eq!(as_asked, 5 * 2 * 2);
    }

    fn read(read: Read) -> (Verified, Object) {
        let opened = Opened {
            title: "Order shipped".into(),
            read,
            looked: None,
        };
        verdict(&opened, APP)
    }

    fn why(verified: Verified) -> String {
        verified.why().expect("verified").to_owned()
    }

    #[test]
    fn on_android_only_the_app_read_in_front_is_an_opened_notification() {
        let (verified, after) = read(front(APP, Stayed::Stayed));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            serde_json::Value::Object(after),
            serde_json::json!({
                "opened": "Order shipped", "front": APP, "readThrough": "adb dumpsys activity",
            })
        );
        let (verified, after) = read(front("com.example.other", Stayed::Never));
        assert!(why(verified).contains("com.example.other is resumed, not com.example.app"));
        assert_eq!(after["front"], "com.example.other");
        let (verified, after) = read(Read::Front(Ok((None, Stayed::Never))));
        assert!(why(verified).contains("no resumed activity"));
        assert!(after["front"].is_null());
        let (verified, after) = read(front("com.example.other", Stayed::Lost(1)));
        assert_eq!(
            why(verified),
            "the notification was touched and left the shade, and adb dumpsys activity said \
             com.example.app was resumed and it did not stay so for 0.5 s on end (once in the \
             3 s it was looked for): com.example.other is resumed"
        );
        assert_eq!(after["front"], "com.example.other");
        assert!(!after.contains_key("readThrough"), "{after:?}");
        let (verified, after) = read(Read::Front(Ok((None, Stayed::Lost(2)))));
        assert!(why(verified).ends_with("): it names no resumed activity"));
        assert!(after["front"].is_null());
        let (verified, after) = read(Read::Front(Err("device offline".into())));
        assert!(why(verified).contains("failed: device offline"));
        assert!(!after.contains_key("front"), "{after:?}");
    }

    #[test]
    fn on_ios_the_delivered_list_is_what_was_read() {
        let (verified, after) = read(Read::LeftTheDeliveredList);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after["readThrough"], "the app's delivered notifications");
        assert!(!after.contains_key("front"), "{after:?}");
    }

    #[test]
    fn android_front_read_distinguishes_a_lost_app_from_an_unread_front() {
        use smix_runner_wire::ReadOutcome::{Differs, Matched, Unread};
        const OTHER: &str = "com.example.other";
        let cases = [
            (front(APP, Stayed::Stayed), Matched),
            (front(OTHER, Stayed::Lost(1)), Differs),
            (Read::Front(Ok((None, Stayed::Lost(1)))), Unread),
            (front(OTHER, Stayed::Never), Differs),
            (Read::Front(Ok((None, Stayed::Never))), Unread),
            (Read::Front(Err("device offline".into())), Unread),
        ];
        let mut checked = 0;
        for (input, expected) in cases {
            let (verified, _) = read(input);
            assert_eq!(verified.read_outcome(), expected, "{verified:?}");
            checked += 1;
        }
        assert_eq!(checked, 6);
        let (verified, _) = read(Read::Front(Ok((None, Stayed::Lost(1)))));
        assert_eq!(
            verified.why(),
            Some(
                "the notification was touched and left the shade, and adb dumpsys activity said \
                  com.example.app was resumed and it did not stay so for 0.5 s on end (once in the \
                  3 s it was looked for): it names no resumed activity"
            ),
        );
    }

    #[test]
    fn a_notification_front_mismatch_keeps_the_package_and_cause() {
        const OTHER: &str = "com.example.other";
        let mut checked = 0;
        for stayed in [Stayed::Lost(1), Stayed::Never] {
            let not = read(front(OTHER, stayed)).0.split().unwrap_err();
            assert_eq!(not.read(), Some(&ReadValue::of(json!({"front": OTHER}))));
            assert_eq!(
                not.whose(),
                Some(FailureCode::AppNotInForeground.usual_cause())
            );
            assert_eq!(not.whose(), Some(smix_error::Cause::Device));
            checked += 1;
        }
        assert_eq!(checked, 2);
    }
}

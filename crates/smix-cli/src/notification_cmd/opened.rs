//! What `smix sim notification tap` read after it touched a notification,
//! and what that read is worth.

use crate::outcome::{Verified, changes, fields};

type Object = serde_json::Map<String, serde_json::Value>;

/// A notification that was touched, and the read made afterwards.
#[derive(Debug)]
pub(super) struct Opened {
    pub(super) title: String,
    pub(super) read: Read,
}

/// The read made after the touch.
#[derive(Debug)]
pub(super) enum Read {
    /// iOS: the notification is no longer among the app's delivered ones.
    /// Nothing says which app is in front on a simulator.
    LeftTheDeliveredList,
    /// iOS: a banner kept in no list was touched and is off the screen.
    BannerLeft,
    /// Android: the package `adb dumpsys activity` names as resumed, read
    /// once more after the tap had seen the notification opened.
    Front(Result<Option<String>, String>),
}

/// Whether the read shows the notification opened, and what it carried.
fn verdict(opened: &Opened, app: &str) -> (Verified, Object) {
    let title = &opened.title;
    match &opened.read {
        Read::LeftTheDeliveredList => (
            Verified::read_as_asked(&opened.read),
            fields!({ "opened": title, "readThrough": "the app's delivered notifications" }),
        ),
        Read::BannerLeft => (
            Verified::No(format!(
                "the banner {title:?} was touched and is off the screen, which a banner is \
                 a few seconds after it shows whether or not it was opened; it is kept in \
                 no list, so nothing else was read"
            )),
            fields!({ "bannerOnScreen": false }),
        ),
        Read::Front(Ok(Some(front))) if front == app => (
            Verified::read_as_asked(front),
            fields!({ "opened": title, "front": front, "readThrough": "adb dumpsys activity" }),
        ),
        Read::Front(Ok(Some(front))) => (
            Verified::No(format!(
                "the notification was touched and left the shade, and adb dumpsys activity \
                 says {front} is resumed, not {app}"
            )),
            fields!({ "opened": title, "front": front }),
        ),
        Read::Front(Ok(None)) => (
            Verified::No(format!(
                "the notification was touched and left the shade, and adb dumpsys activity \
                 names no resumed activity, so {app} was not read as in front"
            )),
            fields!({ "opened": title, "front": null }),
        ),
        Read::Front(Err(e)) => (
            Verified::No(format!(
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
        let (verified, after) = verdict(self, app);
        changes::SIM_NOTIFICATION_TAP
            .done(crate::sim_read_back::device(device_ref, id), verified)
            .after(&after)
            .print();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "com.example.app";

    fn read(read: Read) -> (Verified, Object) {
        let opened = Opened {
            title: "Order shipped".into(),
            read,
        };
        verdict(&opened, APP)
    }

    fn why(verified: Verified) -> String {
        match verified {
            Verified::No(why) => why,
            Verified::Yes(_) => panic!("verified"),
        }
    }

    #[test]
    fn on_android_only_the_app_read_in_front_is_an_opened_notification() {
        let (verified, after) = read(Read::Front(Ok(Some(APP.into()))));
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            serde_json::Value::Object(after),
            serde_json::json!({
                "opened": "Order shipped", "front": APP, "readThrough": "adb dumpsys activity",
            })
        );
        let (verified, after) = read(Read::Front(Ok(Some("com.example.other".into()))));
        assert!(why(verified).contains("com.example.other is resumed, not com.example.app"));
        assert_eq!(after["front"], "com.example.other");
        let (verified, after) = read(Read::Front(Ok(None)));
        assert!(why(verified).contains("no resumed activity"));
        assert!(after["front"].is_null());
        let (verified, after) = read(Read::Front(Err("device offline".into())));
        assert!(why(verified).contains("failed: device offline"));
        assert!(!after.contains_key("front"), "{after:?}");
    }

    #[test]
    fn on_ios_the_delivered_list_is_what_was_read_and_a_banner_leaving_is_no_evidence() {
        let (verified, after) = read(Read::LeftTheDeliveredList);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after["readThrough"], "the app's delivered notifications");
        assert!(!after.contains_key("front"), "{after:?}");
        let (verified, after) = read(Read::BannerLeft);
        assert!(why(verified).contains("whether or not it was opened"));
        assert_eq!(
            serde_json::Value::Object(after),
            serde_json::json!({ "bannerOnScreen": false })
        );
    }
}

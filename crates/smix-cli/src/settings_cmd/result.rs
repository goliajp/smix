//! What `smix sim settings name=value …` says it changed: every setting as
//! read before and after, and whether each one asked for reads as asked.

use std::collections::BTreeMap;

use super::key::{Key, Platform, Value};
use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};

type Object = serde_json::Map<String, serde_json::Value>;

/// The settings read, by the name each is set with.
pub(super) fn by_name(read: &BTreeMap<Key, Value>) -> Object {
    read.iter()
        .map(|(k, v)| (k.name().to_owned(), v.json()))
        .collect()
}

/// What reading the settings prints beside `ok`: the device as every
/// result names one, its settings by name, and the ones its platform has
/// no place for with the reason, the ones that could not be read with
/// theirs (a setting in neither `settings` nor `notRead` has no reason
/// kept), and in `notes` what a device says that a value read does not.
pub(super) fn read(
    device: &Device,
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    keyboard: &super::hardware_keyboard::KeyboardRead,
    app: Option<&serde_json::Value>,
) -> Object {
    let of_keyboard = |said: &Option<String>| -> Object {
        said.iter()
            .map(|s| (Key::HardwareKeyboard.name().to_owned(), s.as_str().into()))
            .collect()
    };
    let not_read = of_keyboard(&keyboard.unread);
    let notes = of_keyboard(&keyboard.note);
    let missing: Object = Key::ALL
        .iter()
        .filter_map(|k| {
            k.missing_on(platform)
                .map(|why| (k.name().to_owned(), why.into()))
        })
        .collect();
    fields!({
        "device": device,
        "platform": platform.name(),
        "settings": by_name(read),
        "notOnThisPlatform": missing,
        "notRead": not_read,
        "notes": notes,
        "app": app,
    })
}

/// The settings asked for that do not read as asked, as a verdict on
/// `read`, the settings as they were read after the change.
pub(crate) fn read_as_asked<T: ?Sized>(read: &T, missed: &[String]) -> Verified {
    if missed.is_empty() {
        Verified::read_as_asked(read)
    } else {
        Verified::No(missed.join("; "))
    }
}

/// The result of changing settings on `device`: `settings` as the read
/// form prints them, before and after, and `app` beside the ones after
/// when the command was asked what one app sees.
pub(super) fn changed(
    device: Device,
    before: &BTreeMap<Key, Value>,
    after: &BTreeMap<Key, Value>,
    app: Option<&serde_json::Value>,
    missed: &[String],
) -> Outcome {
    let mut now = fields!({ "settings": by_name(after) });
    if let Some(app) = app {
        now.insert("app".into(), app.clone());
    }
    changes::SIM_SETTINGS
        .done(Some(device), read_as_asked(after, missed))
        .before(&fields!({ "settings": by_name(before) }))
        .after(&now)
}

/// The result of changing this machine's defaults, read again from the
/// file they are kept in.
pub(super) fn defaults_changed(
    before: &BTreeMap<String, String>,
    wrote: &BTreeMap<String, String>,
    read: Result<BTreeMap<String, String>, String>,
) -> Outcome {
    let (after, verified) = match read {
        Ok(read) if read == *wrote => {
            let seen = Verified::read_as_asked(&read);
            (Some(read), seen)
        }
        Ok(read) => (
            Some(read),
            Verified::No("the defaults file reads back different from what was written".into()),
        ),
        Err(e) => (
            None,
            Verified::No(format!("the defaults file could not be read back: {e}")),
        ),
    };
    let result = changes::SIM_SETTINGS
        .done(None, verified)
        .before(&fields!({ "defaults": before }));
    match after {
        Some(after) => result.after(&fields!({ "defaults": after })),
        None => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    fn said(outcome: &Outcome) -> serde_json::Value {
        serde_json::to_value(outcome).expect("a result serializes")
    }

    fn one(k: Key, v: Value) -> BTreeMap<Key, Value> {
        BTreeMap::from([(k, v)])
    }

    #[test]
    fn a_setting_that_reads_otherwise_is_said_and_both_reads_are_carried() {
        let device = Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        };
        let before = one(Key::Appearance, Value::Text("light".into()));
        let after = one(Key::Appearance, Value::Text("light".into()));
        let missed = ["appearance was set to dark and reads light".to_string()];
        let app = serde_json::json!({ "id": "a.b" });
        let got = said(&changed(
            device.clone(),
            &before,
            &after,
            Some(&app),
            &missed,
        ));
        assert_eq!(
            got,
            serde_json::json!({
                "ok": true,
                "device": { "id": "emulator-5998", "kind": "emulator" },
                "verb": "sim settings",
                "before": { "settings": { "appearance": "light" } },
                "after": { "settings": { "appearance": "light" }, "app": { "id": "a.b" } },
                "verified": false,
                "why": "appearance was set to dark and reads light",
            })
        );
        let after = one(Key::Appearance, Value::Text("dark".into()));
        let got = said(&changed(device, &before, &after, None, &[]));
        assert_eq!(got["verified"], true);
        assert_eq!(
            got["after"],
            serde_json::json!({ "settings": { "appearance": "dark" } })
        );
    }

    #[test]
    fn reading_names_the_device_as_a_result_does() {
        let device = Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        };
        let settings = one(Key::Appearance, Value::Text("dark".into()));
        let said = super::super::hardware_keyboard::KeyboardRead::default;
        let got =
            serde_json::Value::Object(read(&device, Platform::Android, &settings, &said(), None));
        assert_eq!(got["notRead"], serde_json::json!({}));
        assert_eq!(got["notes"], serde_json::json!({}));
        let mut keyboard = said();
        keyboard.unread = Some("no runner is recorded".into());
        let unread = read(&device, Platform::Ios, &settings, &keyboard, None);
        assert_eq!(unread["notes"], serde_json::json!({}));
        let mut keyboard = said();
        keyboard.note = Some("the device reports a keyboard".into());
        let noted = read(&device, Platform::Ios, &settings, &keyboard, None);
        assert_eq!(noted["notRead"], serde_json::json!({}));
        assert_eq!(
            noted["notes"],
            serde_json::json!({ "hardware-keyboard": "the device reports a keyboard" })
        );
        assert_eq!(
            unread["notRead"],
            serde_json::json!({ "hardware-keyboard": "no runner is recorded" })
        );
        assert_eq!(
            got["device"],
            serde_json::json!({ "id": "emulator-5998", "kind": "emulator" })
        );
        assert_eq!(got["platform"], "android");
        assert_eq!(got["settings"], serde_json::json!({ "appearance": "dark" }));
        assert!(got["app"].is_null());
        let missing = got["notOnThisPlatform"].as_object().expect("an object");
        let expected = Key::ALL
            .iter()
            .filter(|k| k.missing_on(Platform::Android).is_some())
            .count();
        assert!(expected > 0, "no setting is missing on Android");
        assert_eq!(missing.len(), expected);
    }

    #[test]
    fn defaults_are_verified_by_the_file_read_again() {
        let d = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        let before = d(&[]);
        let wrote = d(&[("language", "en")]);
        let got = said(&defaults_changed(&before, &wrote, Ok(wrote.clone())));
        assert_eq!(got["verified"], true);
        assert!(got["device"].is_null());
        assert_eq!(got["before"], serde_json::json!({ "defaults": {} }));
        assert_eq!(
            got["after"],
            serde_json::json!({ "defaults": { "language": "en" } })
        );
        let got = said(&defaults_changed(&before, &wrote, Ok(d(&[]))));
        assert_eq!(got["verified"], false);
        let got = said(&defaults_changed(&before, &wrote, Err("gone".into())));
        assert!(got["after"].is_null());
        assert_eq!(got["why"], "the defaults file could not be read back: gone");
    }
}

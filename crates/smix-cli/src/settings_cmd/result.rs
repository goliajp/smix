//! What `smix sim settings name=value …` says it changed: every setting as
//! read before and after, and whether each one asked for reads as asked.

use std::collections::BTreeMap;

use smix_error::Cause;
use smix_runner_wire::ReadValue;

use super::key::{Key, Platform, Value};
use super::miss::{self, Miss};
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
    // unknown, or known from this machine's record with the device unasked
    let not_read = of_keyboard(&keyboard.unread.clone().or(keyboard.unanswered.clone()));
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
pub(crate) fn read_as_asked<T: ?Sized>(read: &T, missed: &[Miss]) -> Verified {
    if missed.is_empty() {
        Verified::read_as_asked(read)
    } else if let Some((whose, value)) = top(missed) {
        Verified::differs(whose, value, miss::words(missed))
    } else {
        Verified::unread(miss::words(missed))
    }
}

fn top(missed: &[Miss]) -> Option<(Cause, ReadValue)> {
    let mut differences = missed
        .iter()
        .filter_map(|row| row.not().whose().zip(row.not().read()));
    let (first_cause, first_read) = differences.next()?;
    let common_cause = differences
        .all(|(cause, _)| cause == first_cause)
        .then_some(first_cause);
    Some((common_cause.unwrap_or(first_cause), first_read.clone()))
}

/// The result of changing settings on `device`: `settings` as the read
/// form prints them, before and after, and `app` beside the ones after
/// when the command was asked what one app sees.
pub(super) fn changed(
    device: Device,
    before: &BTreeMap<Key, Value>,
    after: &BTreeMap<Key, Value>,
    app: Option<&serde_json::Value>,
    missed: &[Miss],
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
        Ok(read) => {
            let verified = Verified::differs(
                Cause::Smix,
                ReadValue::of(serde_json::json!(read)),
                "the defaults file reads back different from what was written",
            );
            (Some(read), verified)
        }
        Err(e) => (
            None,
            Verified::unread(format!("the defaults file could not be read back: {e}")),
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
    use smix_driver::looked::Unverified;
    use smix_runner_wire::ReadOutcome;
    use smix_simctl::registry::DeviceKind;

    fn said(outcome: &Outcome) -> serde_json::Value {
        serde_json::to_value(outcome).expect("a result serializes")
    }

    fn one(k: Key, v: Value) -> BTreeMap<Key, Value> {
        BTreeMap::from([(k, v)])
    }

    #[test]
    fn a_group_of_misses_keeps_its_first_difference_and_all_its_words() {
        let differing = |cause, word: &str| {
            Miss::beside(Unverified::differs(cause, ReadValue::word(word), word))
        };
        let a = differing(Cause::Device, "a");
        let b = differing(Cause::Device, "b");
        let app = differing(Cause::App, "app");
        let smix = differing(Cause::Smix, "c");
        let unread = Miss::beside(Unverified::unread("unread"));
        let other_unread = Miss::beside(Unverified::unread("also unread"));
        for (rows, cause, word, expected_words) in [
            (
                vec![a.clone(), unread.clone(), b.clone()],
                Some(Cause::Device),
                Some("a"),
                "a; unread; b",
            ),
            (
                vec![unread.clone(), app.clone(), b.clone()],
                Some(Cause::App),
                Some("app"),
                "unread; app; b",
            ),
            (vec![b, app], Some(Cause::Device), Some("b"), "b; app"),
            (
                vec![unread.clone(), smix],
                Some(Cause::Smix),
                Some("c"),
                "unread; c",
            ),
            (
                vec![unread, other_unread],
                None,
                None,
                "unread; also unread",
            ),
        ] {
            let result = read_as_asked(&(), &rows);
            let expected = if cause.is_some() {
                ReadOutcome::Differs
            } else {
                ReadOutcome::Unread
            };
            assert_eq!(result.read_outcome(), expected);
            let not = result.split().expect_err("missed settings");
            assert_eq!(not.whose(), cause);
            assert_eq!(not.read(), word.map(ReadValue::word).as_ref());
            assert_eq!(not.why(), expected_words);
        }
        assert_eq!(read_as_asked(&(), &[]).read_outcome(), ReadOutcome::Matched);
    }

    #[test]
    fn a_setting_that_reads_otherwise_is_said_and_both_reads_are_carried() {
        let device = Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        };
        let before = one(Key::Appearance, Value::Text("light".into()));
        let after = one(Key::Appearance, Value::Text("light".into()));
        let missed = [Miss::beside(smix_driver::looked::Unverified::differs(
            Cause::Device,
            ReadValue::word("light"),
            "appearance was set to dark and reads light",
        ))];
        let app = serde_json::json!({ "id": "a.b" });
        let got = changed(device.clone(), &before, &after, Some(&app), &missed);
        assert_eq!(
            said(&got),
            serde_json::json!({
                "ok": true,
                "device": { "id": "emulator-5998", "kind": "emulator" },
                "verb": "sim settings",
                "before": { "settings": { "appearance": "light" } },
                "after": {
                    "settings": { "appearance": "light" },
                    "app": { "id": "a.b" },
                    "read": "settings-store",
                },
                "verified": false,
                "why": "appearance was set to dark and reads light",
                "readOutcome": "differs",
            })
        );
        let after = one(Key::Appearance, Value::Text("dark".into()));
        let got = said(&changed(device, &before, &after, None, &[]));
        assert_eq!(got["verified"], true);
        assert_eq!(
            got["after"],
            serde_json::json!({ "settings": { "appearance": "dark" }, "read": "settings-store" })
        );
    }

    /// A value `key` takes on `platform`, among the words settings are
    /// written in.
    fn a_value(key: Key, platform: Platform) -> Value {
        [
            "on",
            "1",
            "dark",
            "en",
            "US",
            "24",
            "mon",
            "metric",
            "large",
            "320",
            "Asia/Tokyo",
            "1000:500",
            "100:300",
        ]
        .iter()
        .find_map(|word| key.parse(word, platform).ok())
        .unwrap_or_else(|| panic!("no value for {} on {}", key.name(), platform.name()))
    }

    /// The result of asking for `want` and reading `read`, held to what
    /// every result says.
    fn held(
        kind: DeviceKind,
        key: Key,
        missed: Option<Miss>,
        read: Option<&Value>,
        yes: bool,
        at: &str,
    ) {
        let missed: Vec<Miss> = missed.into_iter().collect();
        let after: BTreeMap<Key, Value> = read.map(|v| (key, v.clone())).into_iter().collect();
        let device = Device {
            id: "D".into(),
            kind,
        };
        let got = said(&changed(device, &BTreeMap::new(), &after, None, &missed));
        let object = got.as_object().unwrap_or_else(|| panic!("{at}: {got}"));
        assert_eq!(object["ok"], true, "{at}");
        assert_eq!(object["verb"], "sim settings", "{at}");
        assert_eq!(object["verified"], yes, "{at}");
        match object["why"].as_str() {
            Some(why) => assert!(!yes && !why.trim().is_empty(), "{at}: {got}"),
            None => assert!(yes, "{at}: {got}"),
        }
    }

    /// Every setting on both platforms, read as asked, read otherwise and
    /// not read, beside each thing a keyboard read says: a platform with no
    /// place for it refuses it by name, and every other ends in a result.
    #[test]
    fn every_setting_on_both_platforms_ends_in_a_result_whatever_was_read() {
        use super::super::hardware_keyboard::KeyboardRead;
        use super::super::read_back::{Look, miss_of};
        use crate::outcome::looked::Ended;
        let keyboards = [
            KeyboardRead::default(),
            KeyboardRead {
                unread: Some("no runner is recorded".into()),
                ..Default::default()
            },
            KeyboardRead {
                note: Some("the device reports a keyboard".into()),
                ..Default::default()
            },
        ];
        let other = Value::Text("another value".into());
        let (mut built, mut refused, mut as_asked) = (0, 0, 0);
        for key in Key::ALL {
            for (platform, kind) in [
                (Platform::Ios, DeviceKind::Simulator),
                (Platform::Android, DeviceKind::Emulator),
            ] {
                if let Some(why) = key.missing_on(platform) {
                    assert!(!why.trim().is_empty(), "{}", key.name());
                    refused += 1;
                    continue;
                }
                let want = a_value(key, platform);
                for read in [Some(&want), Some(&other), None] {
                    for keyboard in &keyboards {
                        let at = format!(
                            "{} on {} read={read:?} {keyboard:?}",
                            key.name(),
                            platform.name()
                        );
                        let noted = key == Key::HardwareKeyboard && keyboard.note.is_some();
                        let yes = read == Some(&want) && !noted;
                        let look = Look { read, keyboard };
                        let missed = miss_of(key, &want, &look, Some(&look), Ended::Bound);
                        held(kind, key, missed, read, yes, &at);
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
        assert!(refused > 0, "no setting is missing on a platform");
        let taken = Key::ALL.len() * 2 - refused;
        assert_eq!(built, taken * 3 * keyboards.len());
        // read as asked beside each keyboard read, but for the keyboard's
        // own setting beside a note
        assert_eq!(as_asked, taken * keyboards.len() - 1);
    }

    /// The hardware keyboard, asked on or off, with this machine's record
    /// and the device each reading on, off or not at all.
    #[test]
    fn every_reading_of_the_hardware_keyboard_ends_in_a_result() {
        use super::super::hardware_keyboard::said as keyboard_said;
        use super::super::read_back::{Look, miss_of};
        use crate::outcome::looked::Ended;
        let reads = || [Ok(true), Ok(false), Err("it could not be read".to_string())];
        let (mut built, mut as_asked) = (0, 0);
        for want in [true, false] {
            for set in reads() {
                for device in reads() {
                    let at = format!("want={want} set={set:?} device={device:?}");
                    let yes = set == Ok(want) && device == Ok(want);
                    let (on, keyboard) = keyboard_said("U", set.clone(), device);
                    let read = on.map(Value::Bool);
                    let look = Look {
                        read: read.as_ref(),
                        keyboard: &keyboard,
                    };
                    let want = Value::Bool(want);
                    let missed = miss_of(
                        Key::HardwareKeyboard,
                        &want,
                        &look,
                        Some(&look),
                        Ended::Bound,
                    );
                    held(
                        DeviceKind::Simulator,
                        Key::HardwareKeyboard,
                        missed,
                        read.as_ref(),
                        yes,
                        &at,
                    );
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(built, 2 * reads().len() * reads().len());
        assert_eq!(as_asked, 2);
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
            serde_json::json!({ "defaults": { "language": "en" }, "read": "settings-store" })
        );
        let got = said(&defaults_changed(&before, &wrote, Ok(d(&[]))));
        assert_eq!(got["verified"], false);
        let got = said(&defaults_changed(&before, &wrote, Err("gone".into())));
        assert!(got["after"].is_null());
        assert_eq!(got["why"], "the defaults file could not be read back: gone");
    }
}

//! The settings on an Android emulator: read in one shell, changed one by
//! one through the system's own settings.

use std::collections::BTreeMap;

use smix_adb::accessibility::{self as a11y, SWITCH_ACCESS, TALKBACK};
use smix_adb::settings::{ANIMATION_SCALES, Read, density_of, night_of};

use super::key::{Key, Value, language, region};
use crate::CliError;
use smix_error::Cause;

/// Every setting the emulator has, as read.
pub(crate) async fn read(serial: &str) -> Result<BTreeMap<Key, Value>, CliError> {
    let adb = smix_adb::AdbClient::new();
    let r = adb.settings(serial).await.map_err(CliError::adb)?;
    let net = adb.network(serial).await.map_err(CliError::adb)?;
    let mut m = from(&r);
    super::device_keys::read_android(&mut m, &r, net);
    Ok(m)
}

fn from(r: &Read) -> BTreeMap<Key, Value> {
    let mut m = BTreeMap::new();
    let services = r.get("secure.enabled_accessibility_services").unwrap_or("");
    m.insert(
        Key::ScreenReader,
        Value::Bool(a11y::lists(services, TALKBACK)),
    );
    m.insert(
        Key::SwitchControl,
        Value::Bool(a11y::lists(services, SWITCH_ACCESS)),
    );
    let scale = |k: &str| {
        r.get(&format!("global.{k}"))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(1.0)
    };
    let scales: Vec<f64> = ANIMATION_SCALES.iter().map(|k| scale(k)).collect();
    m.insert(
        Key::ReduceMotion,
        Value::Bool(scales.iter().all(|s| *s == 0.0)),
    );
    m.insert(Key::WindowAnimationScale, Value::Num(scales[0]));
    m.insert(Key::TransitionAnimationScale, Value::Num(scales[1]));
    m.insert(Key::AnimatorDurationScale, Value::Num(scales[2]));
    let bold = r
        .get("secure.font_weight_adjustment")
        .and_then(|v| v.parse::<i32>().ok());
    m.insert(Key::BoldText, Value::Bool(bold.is_some_and(|w| w > 0)));
    m.insert(
        Key::IncreaseContrast,
        Value::Bool(r.get("secure.high_text_contrast_enabled") == Some("1")),
    );
    let font = r
        .get("system.font_scale")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    m.insert(Key::TextSize, Value::Num(font));
    let density = r.get("density").unwrap_or("");
    m.insert(
        Key::DisplaySize,
        if density.starts_with("Override") {
            density_of(density).map_or(Value::Default, |d| Value::Num(f64::from(d)))
        } else {
            Value::Default
        },
    );
    let night = r.get("night").and_then(night_of).unwrap_or("");
    m.insert(
        Key::Appearance,
        Value::Text(match night {
            "yes" => "dark".into(),
            "no" => "light".into(),
            other => other.into(),
        }),
    );
    let tag = r.get("locale").unwrap_or("");
    if let Some(lang) = language(tag) {
        m.insert(Key::Language, lang);
    }
    m.insert(Key::Region, region(tag).map_or(Value::Default, Value::Text));
    m.insert(
        Key::HourCycle,
        r.get("system.time_12_24")
            .and_then(|v| v.parse().ok())
            .map_or(Value::Default, Value::Num),
    );
    if let Some(tz) = r.get("timezone") {
        m.insert(Key::TimeZone, Value::Text(tz.into()));
    }
    m.insert(Key::Rtl, Value::Bool(r.get("rtl") == Some("1")));
    m
}

/// Make each of `asked` so on `serial`. Language and region go in as one
/// tag, the one not asked for kept as it reads.
pub(crate) async fn set(
    serial: &str,
    asked: &[(Key, Value)],
    now: &BTreeMap<Key, Value>,
) -> Result<(), CliError> {
    let adb = smix_adb::AdbClient::new();
    let e = CliError::adb;
    let get = |k: Key| asked.iter().find(|(a, _)| *a == k).map(|(_, v)| v);
    if let Some(why) = super::device_keys::refusal(asked, now) {
        // two values the caller asked for together that exclude each other
        return Err(CliError::said(Cause::Flow, why));
    }
    let mut accessibility = Vec::new();
    for (k, v) in asked {
        if super::device_keys::set_android(serial, *k, v).await? {
            continue;
        }
        match (k, v) {
            (
                Key::ScreenReader
                | Key::SwitchControl
                | Key::ReduceMotion
                | Key::BoldText
                | Key::IncreaseContrast,
                Value::Bool(on),
            ) => {
                accessibility.push((*k, *on));
            }
            (Key::TextSize, Value::Num(s)) => adb.set_text_scale(serial, *s).await.map_err(e)?,
            (Key::WindowAnimationScale, Value::Num(s)) => adb
                .set_animation_scale(serial, ANIMATION_SCALES[0], *s)
                .await
                .map_err(e)?,
            (Key::TransitionAnimationScale, Value::Num(s)) => adb
                .set_animation_scale(serial, ANIMATION_SCALES[1], *s)
                .await
                .map_err(e)?,
            (Key::AnimatorDurationScale, Value::Num(s)) => adb
                .set_animation_scale(serial, ANIMATION_SCALES[2], *s)
                .await
                .map_err(e)?,
            (Key::DisplaySize, Value::Num(d)) => {
                adb.set_density(serial, Some(*d as u32)).await.map_err(e)?
            }
            (Key::DisplaySize, Value::Default) => adb.set_density(serial, None).await.map_err(e)?,
            (Key::Appearance, Value::Text(t)) => {
                let mode = match t.as_str() {
                    "dark" => "yes",
                    "light" => "no",
                    other => other,
                };
                adb.set_night(serial, mode).await.map_err(e)?;
            }
            (Key::HourCycle, Value::Num(h)) => adb
                .set_hour_cycle(serial, Some(*h as u8))
                .await
                .map_err(e)?,
            (Key::HourCycle, Value::Default) => {
                adb.set_hour_cycle(serial, None).await.map_err(e)?
            }
            (Key::TimeZone, Value::Text(z)) => adb.set_time_zone(serial, z).await.map_err(e)?,
            (Key::Rtl, Value::Bool(on)) => adb.set_force_rtl(serial, *on).await.map_err(e)?,
            (Key::Language | Key::Region, _) => {}
            (k, v) => {
                return Err(CliError::said(
                    Cause::Flow,
                    format!(
                        "{}: {} is not a value an emulator takes",
                        k.name(),
                        v.words()
                    ),
                ));
            }
        }
    }
    if get(Key::Language).is_some() || get(Key::Region).is_some() {
        let lang = get(Key::Language)
            .or_else(|| now.get(&Key::Language))
            .map(Value::words);
        let region = match get(Key::Region).or_else(|| now.get(&Key::Region)) {
            Some(Value::Text(r)) => Some(r.clone()),
            _ => None,
        };
        let tag = match (lang, region) {
            (Some(l), Some(r)) => format!("{l}-{r}"),
            (Some(l), None) => l,
            // the device's settings were read and have no language
            (None, _) => {
                return Err(CliError::said(
                    Cause::Device,
                    "the emulator's language could not be read, so a region alone cannot be set",
                ));
            }
        };
        adb.set_locale(serial, &tag).await.map_err(e)?;
    }
    if !accessibility.is_empty() {
        set_switches(serial, &accessibility).await?;
    }
    super::device_keys::saver_after(serial, asked).await
}

fn switch(k: Key) -> Option<a11y::Switch> {
    use a11y::Switch as S;
    Some(match k {
        Key::ScreenReader => S::ScreenReader,
        Key::SwitchControl => S::SwitchControl,
        Key::ReduceMotion => S::ReduceMotion,
        Key::BoldText => S::BoldText,
        Key::IncreaseContrast => S::IncreaseContrast,
        _ => return None,
    })
}

/// The accessibility switches in `asked` made so: one whose service the
/// system image lacks is refused, and TalkBack is waited for until apps
/// read it.
async fn set_switches(serial: &str, asked: &[(Key, bool)]) -> Result<(), CliError> {
    let adb = smix_adb::AdbClient::new();
    let e = CliError::adb;
    for (k, on) in asked {
        // only the keys that are switches are handed to this function
        let sw = switch(*k).ok_or_else(|| {
            CliError::said(
                Cause::Smix,
                format!("{} is not an accessibility switch", k.name()),
            )
        })?;
        if *on
            && let Some(service) = sw.service()
            && !adb.has_service(serial, service).await.map_err(e)?
        {
            // the device's system image lacks the service
            return Err(CliError::said(
                Cause::Device,
                format!(
                    "{serial}'s system image has no {} ({service}); an image with Google \
                     Play, or one that includes it, has",
                    k.name()
                ),
            ));
        }
        adb.set_accessibility(serial, sw, *on).await.map_err(e)?;
        if *k == Key::ScreenReader {
            adb.await_touch_exploration(serial, *on).await.map_err(e)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_read_gives_every_setting_in_the_table_s_terms() {
        let r = Read(
            [
                ("global.window_animation_scale", "0"),
                ("global.transition_animation_scale", "0"),
                ("global.animator_duration_scale", "0.5"),
                ("system.font_scale", "1.3"),
                ("system.time_12_24", "24"),
                ("density", "Override density: 560"),
                ("night", "Night mode: yes"),
                ("locale", "ja-JP"),
                ("timezone", "Asia/Tokyo"),
                ("rtl", "1"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        );
        let m = from(&r);
        assert_eq!(
            m[&Key::ReduceMotion],
            Value::Bool(false),
            "one scale is not zero"
        );
        assert_eq!(m[&Key::AnimatorDurationScale], Value::Num(0.5));
        assert_eq!(m[&Key::TextSize], Value::Num(1.3));
        assert_eq!(m[&Key::HourCycle], Value::Num(24.0));
        assert_eq!(m[&Key::DisplaySize], Value::Num(560.0));
        assert_eq!(m[&Key::Appearance], Value::Text("dark".into()));
        assert_eq!(m[&Key::Language], Value::Text("ja".into()));
        assert_eq!(m[&Key::Region], Value::Text("JP".into()));
        assert_eq!(m[&Key::Rtl], Value::Bool(true));
    }

    #[test]
    fn a_device_left_alone_reads_as_its_defaults() {
        let m = from(&Read(
            [("density", "Physical density: 420"), ("locale", "en-US")]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
        ));
        assert_eq!(m[&Key::DisplaySize], Value::Default);
        assert_eq!(m[&Key::HourCycle], Value::Default);
        assert_eq!(m[&Key::WindowAnimationScale], Value::Num(1.0));
        assert_eq!(m[&Key::Rtl], Value::Bool(false));
    }
}

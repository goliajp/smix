//! The settings on an iOS simulator: accessibility from its own domain and
//! `simctl ui`, the regional ones from the global domain.

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;
use smix_simctl::accessibility::Switch;

use super::key::{Key, Value, language, region, weekday_number, weekday_word};
use crate::CliError;
use smix_error::Cause;

fn switch(k: Key) -> Option<Switch> {
    Some(match k {
        Key::ScreenReader => Switch::ScreenReader,
        Key::SwitchControl => Switch::SwitchControl,
        Key::ReduceMotion => Switch::ReduceMotion,
        Key::ReduceTransparency => Switch::ReduceTransparency,
        Key::BoldText => Switch::BoldText,
        Key::IncreaseContrast => Switch::IncreaseContrast,
        _ => return None,
    })
}

/// Whether a simulator keeps the setting in its global preferences file,
/// the one place smix can read and write while it is shut down.
fn in_the_preferences_file(k: Key) -> bool {
    match k {
        Key::Language | Key::Region => true,
        Key::ScreenReader
        | Key::SwitchControl
        | Key::ReduceMotion
        | Key::ReduceTransparency
        | Key::BoldText
        | Key::IncreaseContrast
        | Key::TextSize
        | Key::WindowAnimationScale
        | Key::TransitionAnimationScale
        | Key::AnimatorDurationScale
        | Key::DisplaySize
        | Key::Appearance
        | Key::HourCycle
        | Key::FirstWeekday
        | Key::Units
        | Key::TimeZone
        | Key::Rtl
        | Key::NetworkSpeed
        | Key::NetworkDelay
        | Key::AirplaneMode
        | Key::BatteryLevel
        | Key::Charging
        | Key::BatterySaver
        | Key::DontKeepActivities
        | Key::BackgroundProcessLimit
        | Key::AutoRotate
        | Key::HardwareKeyboard => false,
    }
}

/// Every setting the simulator has, as read. One that is shut down answers
/// from its preferences file, which holds only the language and region.
pub(crate) async fn read(
    simctl: &SimctlClient,
    udid: &str,
) -> Result<BTreeMap<Key, Value>, CliError> {
    if simctl.is_shut_down(udid).await? {
        let (lang, locale) = simctl.locale_on_disk(udid).await.map_err(CliError::from)?;
        let mut m = BTreeMap::new();
        if let Some(lang) = lang.as_deref().and_then(language) {
            m.insert(Key::Language, lang);
        }
        m.insert(
            Key::Region,
            locale
                .as_deref()
                .and_then(region)
                .map_or(Value::Default, Value::Text),
        );
        return Ok(m);
    }
    let snap = simctl
        .settings_snapshot(udid)
        .await
        .map_err(CliError::from)?;
    let regional = snap.regional;
    let mut m = BTreeMap::new();
    for k in Key::ALL {
        if let Some(sw) = switch(k)
            && let Some((_, on)) = snap.accessibility.iter().find(|(s, _)| *s == sw)
        {
            m.insert(k, Value::Bool(*on));
        }
    }
    m.insert(Key::TextSize, Value::Text(snap.text_size));
    m.insert(Key::Appearance, Value::Text(snap.appearance));
    if let Some(lang) = regional.language.as_deref().and_then(language) {
        m.insert(Key::Language, lang);
    }
    m.insert(
        Key::Region,
        regional
            .locale
            .as_deref()
            .and_then(region)
            .map_or(Value::Default, Value::Text),
    );
    m.insert(
        Key::HourCycle,
        regional
            .hour_cycle
            .map_or(Value::Default, |h| Value::Num(f64::from(h))),
    );
    m.insert(
        Key::FirstWeekday,
        regional
            .first_weekday
            .and_then(weekday_word)
            .map_or(Value::Default, |w| Value::Text(w.into())),
    );
    m.insert(
        Key::Units,
        regional.metric.map_or(Value::Default, |m| {
            Value::Text(if m { "metric" } else { "us" }.into())
        }),
    );
    Ok(m)
}

/// Make each of `asked` so on `udid`. Language and region are written
/// together, the one not asked for kept as it reads.
pub(crate) async fn set(
    simctl: &SimctlClient,
    udid: &str,
    asked: &[(Key, Value)],
    now: &BTreeMap<Key, Value>,
) -> Result<(), CliError> {
    let e = |e: smix_simctl::DeviceControlError| CliError::from(e);
    let get = |k: Key| asked.iter().find(|(a, _)| *a == k).map(|(_, v)| v);
    if simctl.is_shut_down(udid).await.map_err(e)? {
        let off: Vec<&str> = asked
            .iter()
            .map(|(k, _)| *k)
            .filter(|k| !in_the_preferences_file(*k))
            .map(Key::name)
            .collect();
        if !off.is_empty() {
            // the simulator's state: it is off
            return Err(CliError::said(
                Cause::Device,
                format!(
                    "{udid} is shut down, and only its language and region can be written \
                     while it is off; boot it to set {}",
                    off.join(", ")
                ),
            ));
        }
    }
    for (k, v) in asked {
        match (k, v) {
            (k, Value::Bool(on)) if switch(*k).is_some() => {
                simctl
                    .set_accessibility(udid, switch(*k).expect("matched"), *on)
                    .await
                    .map_err(e)?;
            }
            (Key::TextSize, Value::Text(t)) => simctl.set_text_size(udid, t).await.map_err(e)?,
            (Key::Appearance, Value::Text(t)) => {
                let mode = if t == "dark" {
                    smix_simctl::Appearance::Dark
                } else {
                    smix_simctl::Appearance::Light
                };
                simctl.set_appearance(udid, mode).await.map_err(e)?;
            }
            (Key::HourCycle, Value::Num(h)) => simctl
                .set_hour_cycle(udid, Some(*h as u8))
                .await
                .map_err(e)?,
            (Key::HourCycle, Value::Default) => {
                simctl.set_hour_cycle(udid, None).await.map_err(e)?
            }
            (Key::FirstWeekday, Value::Text(w)) => simctl
                .set_first_weekday(udid, weekday_number(w))
                .await
                .map_err(e)?,
            (Key::FirstWeekday, Value::Default) => {
                simctl.set_first_weekday(udid, None).await.map_err(e)?
            }
            (Key::Units, Value::Text(u)) => simctl
                .set_metric(udid, Some(u == "metric"))
                .await
                .map_err(e)?,
            (Key::Units, Value::Default) => simctl.set_metric(udid, None).await.map_err(e)?,
            (Key::HardwareKeyboard, Value::Bool(on)) => {
                super::hardware_keyboard::set(udid, *on)?;
            }
            (Key::Language | Key::Region, _) => {}
            (k, v) => {
                return Err(CliError::said(
                    Cause::Flow,
                    format!(
                        "{}: {} is not a value a simulator takes",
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
            .map(Value::words)
            // the device's settings were read and have no language
            .ok_or_else(|| {
                CliError::said(
                    Cause::Device,
                    "the simulator's language could not be read, so a region alone cannot be set",
                )
            })?;
        let region = match get(Key::Region).or_else(|| now.get(&Key::Region)) {
            Some(Value::Text(r)) => Some(r.clone()),
            _ => None,
        };
        let tag = region
            .as_ref()
            .map_or_else(|| lang.clone(), |r| format!("{lang}-{r}"));
        let base = lang.split('-').next().unwrap_or(&lang);
        let locale = region.map(|r| format!("{base}_{r}"));
        simctl
            .set_locale(udid, &tag, locale.as_deref())
            .await
            .map_err(e)?;
    }
    Ok(())
}

//! The settings that are the device's conditions rather than the user's
//! preferences: network speed and delay, airplane mode, the battery,
//! battery saver, the developer options that end activities and
//! background processes, and auto-rotate. An emulator has each; a
//! simulator has none, for the reasons given.

use std::collections::BTreeMap;

use smix_adb::device_state::{Delay, NETWORK_DELAYS, NETWORK_SPEEDS, Network, Speed};
use smix_adb::settings::Read;

use super::key::{Key, Value};

/// Why a simulator has no such setting.
pub(super) fn missing_on_ios(key: Key) -> Option<&'static str> {
    match key {
        Key::NetworkSpeed | Key::NetworkDelay => Some(
            "a simulator uses the Mac's own network; slowing it means the Mac's Network Link \
             Conditioner, which slows every app on the Mac",
        ),
        Key::AirplaneMode => Some("a simulator has no radios; it uses the Mac's own network"),
        Key::BatteryLevel | Key::Charging | Key::BatterySaver => Some(
            "a simulator has no battery: an app reads its state as unknown, and Low Power Mode \
             has no switch (`simctl status_bar` only paints the status bar)",
        ),
        Key::DontKeepActivities | Key::BackgroundProcessLimit => Some(
            "iOS has no such switch; the system suspends an app it leaves and ends it on its \
             own terms (end it yourself with `stopApp`)",
        ),
        Key::AutoRotate => Some(
            "a simulator's rotation lock has no command-line setting; turn the device with \
             `smix sim orientation`",
        ),
        _ => None,
    }
}

/// `text` as one of the four settings here that are not on / off.
pub(super) fn parse(key: Key, t: &str) -> Result<Value, String> {
    match key {
        Key::NetworkSpeed => speed(t).ok_or_else(|| {
            format!(
                "{}, or download:upload in whole kbit/s (1000:500)",
                names(NETWORK_SPEEDS.map(|s| s.0))
            )
        }),
        Key::NetworkDelay => delay(t).ok_or_else(|| {
            format!(
                "{}, or the least:most latency in ms (100:300)",
                names(NETWORK_DELAYS.map(|d| d.0))
            )
        }),
        Key::BatteryLevel => t
            .parse::<u8>()
            .ok()
            .filter(|n| *n <= 100)
            .map(|n| Value::Num(f64::from(n)))
            .ok_or_else(|| "a whole percent from 0 to 100".into()),
        Key::BackgroundProcessLimit if t == "default" => Ok(Value::Default),
        Key::BackgroundProcessLimit => t
            .parse::<u16>()
            .ok()
            .filter(|n| *n <= 1024)
            .map(|n| Value::Num(f64::from(n)))
            .ok_or_else(|| "how many background processes to keep, 0 to 1024, or default".into()),
        other => unreachable!("{} is not parsed here", other.name()),
    }
}

fn names<const N: usize>(n: [&str; N]) -> String {
    n.join(", ")
}

fn pair<T: std::str::FromStr>(t: &str) -> Option<(T, T)> {
    let (a, b) = t.split_once(':')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// A network speed in the words the table reads it in: the emulator's
/// name for it when it has one, else `download:upload` in kbit/s.
fn speed_words(down_bps: u64, up_bps: u64) -> String {
    if let Some((name, ..)) = NETWORK_SPEEDS
        .iter()
        .find(|(_, d, u)| (*d, *u) == (down_bps, up_bps))
    {
        return (*name).to_owned();
    }
    let kbps = |b: u64| {
        if b.is_multiple_of(1000) {
            (b / 1000).to_string()
        } else {
            format!("{:.1}", b as f64 / 1000.0)
        }
    };
    format!("{}:{}", kbps(down_bps), kbps(up_bps))
}

fn delay_words(min: u32, max: u32) -> String {
    NETWORK_DELAYS
        .iter()
        .find(|(_, a, b)| (*a, *b) == (min, max))
        .map_or_else(|| format!("{min}:{max}"), |(name, ..)| (*name).to_owned())
}

fn speed(t: &str) -> Option<Value> {
    let lower = t.to_ascii_lowercase();
    let (down, up) = match NETWORK_SPEEDS.iter().find(|(n, ..)| *n == lower) {
        Some((_, d, u)) => (*d, *u),
        None => {
            let (d, u) = pair::<u64>(t)?;
            // 0:0 would be "no limit", which has its name
            if d == 0 || u == 0 {
                return None;
            }
            (d.checked_mul(1000)?, u.checked_mul(1000)?)
        }
    };
    Some(Value::Text(speed_words(down, up)))
}

fn delay(t: &str) -> Option<Value> {
    let lower = t.to_ascii_lowercase();
    let (min, max) = match NETWORK_DELAYS.iter().find(|(n, ..)| *n == lower) {
        Some((_, a, b)) => (*a, *b),
        None => pair::<u32>(t).filter(|(a, b)| a <= b)?,
    };
    Some(Value::Text(delay_words(min, max)))
}

/// These settings as one read of the emulator gives them.
pub(super) fn read_android(m: &mut BTreeMap<Key, Value>, r: &Read, net: Network) {
    m.insert(
        Key::NetworkSpeed,
        Value::Text(speed_words(net.download_bps, net.upload_bps)),
    );
    m.insert(
        Key::NetworkDelay,
        Value::Text(delay_words(net.min_latency_ms, net.max_latency_ms)),
    );
    let on = |k: &str| Value::Bool(r.get(k) == Some("1"));
    m.insert(Key::AirplaneMode, on("global.airplane_mode_on"));
    m.insert(
        Key::DontKeepActivities,
        on("global.always_finish_activities"),
    );
    // unset is the system's default, which turns with the device
    m.insert(
        Key::AutoRotate,
        Value::Bool(r.get("system.accelerometer_rotation") != Some("0")),
    );
    if let Some(level) = r.get("battery.level").and_then(|l| l.parse::<f64>().ok()) {
        m.insert(Key::BatteryLevel, Value::Num(level));
    }
    // BatteryManager's charging is its status: 2 charging, 5 full
    if let Some(status) = r.get("battery.status") {
        m.insert(Key::Charging, Value::Bool(matches!(status, "2" | "5")));
    }
    if let Some(saver) = r.get("saver") {
        m.insert(Key::BatterySaver, Value::Bool(saver == "ON"));
    }
    m.insert(
        Key::BackgroundProcessLimit,
        match (r.get("cached.config"), r.get("cached.max")) {
            (Some(_), Some(max)) => max.parse().map_or(Value::Default, Value::Num),
            _ => Value::Default,
        },
    );
}

/// Make the settings here among `asked` so on `serial`; `false` for a key
/// that is not one of them. Battery saver is left to [`saver_after`].
pub(super) async fn set_android(
    serial: &str,
    key: Key,
    value: &Value,
) -> Result<bool, crate::CliError> {
    let adb = smix_adb::AdbClient::new();
    let e = crate::CliError::adb;
    match (key, value) {
        (Key::NetworkSpeed, Value::Text(t)) => {
            let s = match pair::<u64>(t) {
                Some((down, up)) => Speed::Kbps { down, up },
                None => Speed::Named(t),
            };
            adb.set_network_speed(serial, s).await.map_err(e)?;
        }
        (Key::NetworkDelay, Value::Text(t)) => {
            let d = match pair::<u32>(t) {
                Some((min, max)) => Delay::Ms { min, max },
                None => Delay::Named(t),
            };
            adb.set_network_delay(serial, d).await.map_err(e)?;
        }
        (Key::AirplaneMode, Value::Bool(on)) => {
            adb.set_airplane_mode(serial, *on).await.map_err(e)?;
        }
        (Key::BatteryLevel, Value::Num(n)) => {
            adb.set_battery_level(serial, *n as u8).await.map_err(e)?;
        }
        (Key::Charging, Value::Bool(on)) => adb.set_charging(serial, *on).await.map_err(e)?,
        (Key::DontKeepActivities, Value::Bool(on)) => adb
            .set_always_finish_activities(serial, *on)
            .await
            .map_err(e)?,
        (Key::BackgroundProcessLimit, Value::Num(n)) => adb
            .set_background_process_limit(serial, Some(*n as u32))
            .await
            .map_err(e)?,
        (Key::BackgroundProcessLimit, Value::Default) => adb
            .set_background_process_limit(serial, None)
            .await
            .map_err(e)?,
        (Key::AutoRotate, Value::Bool(on)) => adb.set_auto_rotate(serial, *on).await.map_err(e)?,
        (Key::BatterySaver, Value::Bool(_)) => {}
        _ => return Ok(false),
    }
    Ok(true)
}

/// Why `asked` cannot be made so, said before anything is changed: the
/// system keeps battery saver off while the device charges, so turning it
/// on there would be set and read back off.
pub(super) fn refusal(asked: &[(Key, Value)], now: &BTreeMap<Key, Value>) -> Option<String> {
    let get = |k: Key| asked.iter().find(|(a, _)| *a == k).map(|(_, v)| v);
    let charging = get(Key::Charging).or_else(|| now.get(&Key::Charging));
    (get(Key::BatterySaver) == Some(&Value::Bool(true)) && charging == Some(&Value::Bool(true)))
        .then(|| {
            "battery-saver=on: Android keeps battery saver off while the device charges; \
             add charging=off"
                .into()
        })
}

/// Battery saver, set last, once the charger is as asked.
pub(super) async fn saver_after(
    serial: &str,
    asked: &[(Key, Value)],
) -> Result<(), crate::CliError> {
    let Some((_, Value::Bool(on))) = asked.iter().find(|(k, _)| *k == Key::BatterySaver) else {
        return Ok(());
    };
    smix_adb::AdbClient::new()
        .set_battery_saver(serial, *on)
        .await
        .map_err(crate::CliError::adb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_or_delay_reads_by_the_emulator_s_name_when_it_has_one() {
        assert_eq!(speed("EDGE"), Some(Value::Text("edge".into())));
        assert_eq!(speed("473:473"), Some(Value::Text("473:473".into())));
        assert_eq!(speed("57:14"), Some(Value::Text("57:14".into())));
        assert_eq!(speed_words(57_600, 14_400), "hscsd");
        assert_eq!(speed_words(500_000, 1_000_000), "500:1000");
        assert_eq!(speed_words(473_640, 1_000), "473.6:1");
        assert_eq!(speed_words(0, 0), "full");
        assert_eq!(speed("0:500"), None, "no limit is `full`");
        assert_eq!(speed("fast"), None);
        // gprs's delay is umts's, so it reads as umts
        assert_eq!(delay("gprs"), Some(Value::Text("umts".into())));
        assert_eq!(delay("80:400"), Some(Value::Text("edge".into())));
        assert_eq!(delay("100:300"), Some(Value::Text("100:300".into())));
        assert_eq!(delay("300:100"), None);
    }

    #[test]
    fn one_read_gives_the_conditions_in_the_table_s_terms() {
        let r = Read(
            [
                ("global.airplane_mode_on", "1"),
                ("system.accelerometer_rotation", "0"),
                ("battery.level", "42"),
                ("battery.status", "3"),
                ("saver", "ON"),
                ("cached.config", "0"),
                ("cached.max", "0"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        );
        let mut m = BTreeMap::new();
        read_android(
            &mut m,
            &r,
            Network {
                download_bps: 473_600,
                upload_bps: 473_600,
                min_latency_ms: 0,
                max_latency_ms: 0,
            },
        );
        assert_eq!(m[&Key::NetworkSpeed], Value::Text("edge".into()));
        assert_eq!(m[&Key::NetworkDelay], Value::Text("none".into()));
        assert_eq!(m[&Key::AirplaneMode], Value::Bool(true));
        assert_eq!(m[&Key::AutoRotate], Value::Bool(false));
        assert_eq!(m[&Key::DontKeepActivities], Value::Bool(false));
        assert_eq!(m[&Key::BatteryLevel], Value::Num(42.0));
        assert_eq!(m[&Key::Charging], Value::Bool(false));
        assert_eq!(m[&Key::BatterySaver], Value::Bool(true));
        assert_eq!(m[&Key::BackgroundProcessLimit], Value::Num(0.0));
        let mut d = BTreeMap::new();
        read_android(
            &mut d,
            &Read::default(),
            Network {
                download_bps: 0,
                upload_bps: 0,
                min_latency_ms: 0,
                max_latency_ms: 0,
            },
        );
        assert_eq!(d[&Key::BackgroundProcessLimit], Value::Default);
        assert_eq!(d[&Key::AutoRotate], Value::Bool(true));
        assert_eq!(d[&Key::NetworkSpeed], Value::Text("full".into()));
    }

    #[test]
    fn every_condition_has_a_reason_on_ios_and_none_of_the_preferences_gains_one() {
        let here = [
            Key::NetworkSpeed,
            Key::NetworkDelay,
            Key::AirplaneMode,
            Key::BatteryLevel,
            Key::Charging,
            Key::BatterySaver,
            Key::DontKeepActivities,
            Key::BackgroundProcessLimit,
            Key::AutoRotate,
        ];
        let mut counted = 0;
        for k in Key::ALL {
            assert_eq!(
                missing_on_ios(k).is_some(),
                here.contains(&k),
                "{}",
                k.name()
            );
            counted += usize::from(here.contains(&k));
        }
        assert_eq!(counted, here.len());
    }

    #[test]
    fn battery_saver_on_the_charger_is_refused_before_anything_changes() {
        let on = |k: Key, b: bool| (k, Value::Bool(b));
        let charging: BTreeMap<Key, Value> = [on(Key::Charging, true)].into();
        assert!(refusal(&[on(Key::BatterySaver, true)], &charging).is_some());
        assert!(
            refusal(
                &[on(Key::Charging, false), on(Key::BatterySaver, true)],
                &charging
            )
            .is_none()
        );
        let unplugged: BTreeMap<Key, Value> = [on(Key::Charging, false)].into();
        assert!(
            refusal(
                &[on(Key::Charging, true), on(Key::BatterySaver, true)],
                &unplugged
            )
            .is_some()
        );
        assert!(refusal(&[on(Key::BatterySaver, false)], &charging).is_none());
    }
}

//! The settings `smix sim settings` reads and changes: each one's name, the
//! values it takes, and whether a platform has it.

/// The platform a device is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    Ios,
    Android,
}

impl Platform {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

/// One setting, under one name on both platforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    ScreenReader,
    SwitchControl,
    ReduceMotion,
    ReduceTransparency,
    BoldText,
    IncreaseContrast,
    TextSize,
    WindowAnimationScale,
    TransitionAnimationScale,
    AnimatorDurationScale,
    DisplaySize,
    Appearance,
    Language,
    Region,
    HourCycle,
    FirstWeekday,
    Units,
    TimeZone,
    Rtl,
    NetworkSpeed,
    NetworkDelay,
    AirplaneMode,
    BatteryLevel,
    Charging,
    BatterySaver,
    DontKeepActivities,
    BackgroundProcessLimit,
    AutoRotate,
    HardwareKeyboard,
}

/// A setting's value. `Default` is the platform's own: what the device
/// does when nobody set it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Bool(bool),
    Num(f64),
    Text(String),
    Default,
}

impl Value {
    pub(crate) fn json(&self) -> serde_json::Value {
        match self {
            Self::Bool(b) => (*b).into(),
            Self::Num(n) => (*n).into(),
            Self::Text(t) => t.as_str().into(),
            Self::Default => "default".into(),
        }
    }

    pub(crate) fn words(&self) -> String {
        match self {
            Self::Bool(true) => "on".into(),
            Self::Bool(false) => "off".into(),
            Self::Num(n) => n.to_string(),
            Self::Text(t) => t.clone(),
            Self::Default => "default".into(),
        }
    }

    /// Whether `self` as asked is what `read` says, compared as each kind
    /// is meant: numbers to a millionth, words without case.
    pub(crate) fn agrees(&self, read: &Self) -> bool {
        match (self, read) {
            (Self::Num(a), Self::Num(b)) => (a - b).abs() < 1e-6,
            (Self::Text(a), Self::Text(b)) => a.eq_ignore_ascii_case(b),
            _ => self == read,
        }
    }
}

use super::tag::WEEKDAYS;
pub(crate) use super::tag::{language, region, weekday_number, weekday_word};

impl Key {
    pub(crate) const ALL: [Key; 29] = [
        Self::ScreenReader,
        Self::SwitchControl,
        Self::ReduceMotion,
        Self::ReduceTransparency,
        Self::BoldText,
        Self::IncreaseContrast,
        Self::TextSize,
        Self::WindowAnimationScale,
        Self::TransitionAnimationScale,
        Self::AnimatorDurationScale,
        Self::DisplaySize,
        Self::Appearance,
        Self::Language,
        Self::Region,
        Self::HourCycle,
        Self::FirstWeekday,
        Self::Units,
        Self::TimeZone,
        Self::Rtl,
        Self::NetworkSpeed,
        Self::NetworkDelay,
        Self::AirplaneMode,
        Self::BatteryLevel,
        Self::Charging,
        Self::BatterySaver,
        Self::DontKeepActivities,
        Self::BackgroundProcessLimit,
        Self::AutoRotate,
        Self::HardwareKeyboard,
    ];

    /// The name on the command line, as `name=value`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::ScreenReader => "screen-reader",
            Self::SwitchControl => "switch-control",
            Self::ReduceMotion => "reduce-motion",
            Self::ReduceTransparency => "reduce-transparency",
            Self::BoldText => "bold-text",
            Self::IncreaseContrast => "increase-contrast",
            Self::TextSize => "text-size",
            Self::WindowAnimationScale => "window-animation-scale",
            Self::TransitionAnimationScale => "transition-animation-scale",
            Self::AnimatorDurationScale => "animator-duration-scale",
            Self::DisplaySize => "display-size",
            Self::Appearance => "appearance",
            Self::Language => "language",
            Self::Region => "region",
            Self::HourCycle => "hour-cycle",
            Self::FirstWeekday => "first-weekday",
            Self::Units => "units",
            Self::TimeZone => "time-zone",
            Self::Rtl => "rtl",
            Self::NetworkSpeed => "network-speed",
            Self::NetworkDelay => "network-delay",
            Self::AirplaneMode => "airplane-mode",
            Self::BatteryLevel => "battery-level",
            Self::Charging => "charging",
            Self::BatterySaver => "battery-saver",
            Self::DontKeepActivities => "dont-keep-activities",
            Self::BackgroundProcessLimit => "background-process-limit",
            Self::AutoRotate => "auto-rotate",
            Self::HardwareKeyboard => "hardware-keyboard",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Key> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// Why `platform` has no such setting, when it has none.
    pub(crate) fn missing_on(self, platform: Platform) -> Option<&'static str> {
        use Platform::{Android, Ios};
        match (self, platform) {
            (Self::ReduceTransparency, Android) => {
                Some("Android has no reduce-transparency setting")
            }
            (
                Self::WindowAnimationScale
                | Self::TransitionAnimationScale
                | Self::AnimatorDurationScale,
                Ios,
            ) => Some("iOS has no animation scales; reduce-motion is its setting"),
            (Self::DisplaySize, Ios) => Some(
                "a simulator has no Display Zoom: the device type fixes the resolution; \
                 boot another device type",
            ),
            (Self::TimeZone, Ios) => Some(
                "a simulator keeps the Mac's time zone; set TZ for one app at launch \
                 (`launchApp` env) instead",
            ),
            (Self::Rtl, Ios) => Some(
                "iOS has no device-wide right-to-left switch; set an RTL language \
                 (language=ar, he) or force it for one app at launch",
            ),
            (Self::FirstWeekday | Self::Units, Android) => Some(
                "Android keeps these in the locale's regional preferences, which only \
                 Settings can write without root",
            ),
            (Self::HardwareKeyboard, Android) => Some(super::hardware_keyboard::NOT_ON_ANDROID),
            (k, Ios) => super::device_keys::missing_on_ios(k),
            _ => None,
        }
    }

    /// `text` as this setting's value on `platform`.
    pub(crate) fn parse(self, text: &str, platform: Platform) -> Result<Value, String> {
        let t = text.trim();
        let bad = |what: &str| format!("{}: expected {what}, got {t:?}", self.name());
        let number = |lo: f64, hi: f64| {
            t.parse::<f64>()
                .ok()
                .filter(|n| (lo..=hi).contains(n))
                .map(Value::Num)
                .ok_or_else(|| bad(&format!("a number from {lo} to {hi}")))
        };
        match self {
            Self::ScreenReader
            | Self::SwitchControl
            | Self::ReduceMotion
            | Self::ReduceTransparency
            | Self::BoldText
            | Self::IncreaseContrast
            | Self::Rtl
            | Self::AirplaneMode
            | Self::Charging
            | Self::BatterySaver
            | Self::DontKeepActivities
            | Self::AutoRotate
            | Self::HardwareKeyboard => match t.to_ascii_lowercase().as_str() {
                "on" | "true" | "yes" => Ok(Value::Bool(true)),
                "off" | "false" | "no" => Ok(Value::Bool(false)),
                _ => Err(bad("on or off")),
            },
            Self::TextSize => match platform {
                Platform::Android => number(0.85, 2.0),
                Platform::Ios if smix_simctl::accessibility::TEXT_SIZES.contains(&t) => {
                    Ok(Value::Text(t.into()))
                }
                Platform::Ios => Err(bad(&smix_simctl::accessibility::TEXT_SIZES.join(", "))),
            },
            Self::WindowAnimationScale
            | Self::TransitionAnimationScale
            | Self::AnimatorDurationScale => number(0.0, 10.0),
            Self::DisplaySize if t == "default" => Ok(Value::Default),
            Self::DisplaySize => number(72.0, 1280.0),
            Self::Appearance => match t {
                "dark" | "light" => Ok(Value::Text(t.into())),
                "auto" if platform == Platform::Android => Ok(Value::Text(t.into())),
                _ => Err(bad("dark or light (or auto, the schedule, on Android)")),
            },
            Self::Language => {
                language(t).ok_or_else(|| bad("a language tag such as en, ja-JP, zh-Hans"))
            }
            Self::Region => (t.len() == 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
                .then(|| Value::Text(t.to_ascii_uppercase()))
                .ok_or_else(|| bad("a two-letter region such as US, JP")),
            Self::HourCycle => match t {
                "12" | "24" => Ok(Value::Num(t.parse().expect("matched"))),
                "auto" | "default" => Ok(Value::Default),
                _ => Err(bad("12, 24 or auto")),
            },
            Self::FirstWeekday => match WEEKDAYS.iter().position(|d| t.eq_ignore_ascii_case(d)) {
                Some(i) => Ok(Value::Text(WEEKDAYS[i].into())),
                None if t == "auto" || t == "default" => Ok(Value::Default),
                None => Err(bad("sun … sat, or auto")),
            },
            Self::Units => match t {
                "metric" | "us" => Ok(Value::Text(t.into())),
                "auto" | "default" => Ok(Value::Default),
                _ => Err(bad("metric, us or auto")),
            },
            Self::TimeZone => (t.contains('/') && !t.contains(' '))
                .then(|| Value::Text(t.into()))
                .ok_or_else(|| bad("an IANA zone such as Asia/Tokyo")),
            Self::NetworkSpeed
            | Self::NetworkDelay
            | Self::BatteryLevel
            | Self::BackgroundProcessLimit => {
                super::device_keys::parse(self, t).map_err(|what| bad(&what))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_splits_into_language_with_script_and_region() {
        assert_eq!(language("ja-JP"), Some(Value::Text("ja".into())));
        assert_eq!(language("zh-Hans-CN"), Some(Value::Text("zh-Hans".into())));
        assert_eq!(language("en_US"), Some(Value::Text("en".into())));
        assert_eq!(language("x"), None);
        assert_eq!(region("ja-JP").as_deref(), Some("JP"));
        assert_eq!(region("zh-Hans-CN").as_deref(), Some("CN"));
        assert_eq!(region("en"), None);
    }

    #[test]
    fn values_are_read_by_kind_and_refused_with_what_was_expected() {
        let p = Platform::Android;
        assert_eq!(Key::Rtl.parse("ON", p), Ok(Value::Bool(true)));
        assert_eq!(Key::TextSize.parse("2.0", p), Ok(Value::Num(2.0)));
        assert!(
            Key::TextSize
                .parse("3", p)
                .unwrap_err()
                .contains("0.85 to 2")
        );
        assert_eq!(Key::HourCycle.parse("auto", p), Ok(Value::Default));
        assert_eq!(
            Key::FirstWeekday.parse("Mon", p),
            Ok(Value::Text("mon".into()))
        );
        assert_eq!(Key::Region.parse("jp", p), Ok(Value::Text("JP".into())));
        assert!(Key::Appearance.parse("auto", Platform::Ios).is_err());
        assert!(Key::TextSize.parse("large", Platform::Ios).is_ok());
    }

    #[test]
    fn every_setting_is_named_once_and_found_by_its_name() {
        for k in Key::ALL {
            assert_eq!(Key::named(k.name()), Some(k));
        }
        assert_eq!(weekday_number("mon"), Some(2));
        assert_eq!(weekday_word(1), Some("sun"));
        assert_eq!(weekday_word(0), None);
    }

    #[test]
    fn numbers_agree_to_a_millionth_and_words_without_case() {
        assert!(Value::Num(0.5).agrees(&Value::Num(0.500_000_1)));
        assert!(Value::Text("JP".into()).agrees(&Value::Text("jp".into())));
        assert!(!Value::Bool(true).agrees(&Value::Bool(false)));
    }
}

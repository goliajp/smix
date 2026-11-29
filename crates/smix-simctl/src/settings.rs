//! A simulator's user settings beyond accessibility: language, region,
//! hour cycle, first weekday, measurement units and appearance.
//!
//! The regional ones are the global preferences (`NSGlobalDomain`) iOS
//! keeps them in, read in one `defaults read -g`; an app reads them when it
//! starts, so one already running keeps what it started with until it is
//! launched again. Appearance is `simctl ui`, which a running app sees at
//! once.

use std::collections::BTreeMap;

use crate::{DeviceControlError, SimctlClient, simctl_run};

/// The regional settings as read; `None` where the device has never been
/// given one and follows its default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Regional {
    /// The first of `AppleLanguages` (`en-US`).
    pub language: Option<String>,
    /// `AppleLocale` (`en_US`).
    pub locale: Option<String>,
    /// `24` or `12` when forced, `None` when the locale decides.
    pub hour_cycle: Option<u8>,
    /// `AppleFirstWeekday`'s gregorian day, 1 (Sunday) to 7.
    pub first_weekday: Option<u8>,
    /// `true` metric, `false` US units, when set.
    pub metric: Option<bool>,
}

/// A top-level value of an old-style property list as `defaults read`
/// prints it: the text between `Key = ` and its closing `;`.
fn top_level(out: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let body = out.trim().trim_start_matches('{').trim_end_matches('}');
    let (mut depth, mut key, mut cur, mut in_str) = (0i32, None::<String>, String::new(), false);
    for c in body.chars() {
        match c {
            '"' => in_str = !in_str,
            '(' | '{' if !in_str => depth += 1,
            ')' | '}' if !in_str => depth -= 1,
            _ => {}
        }
        if !in_str && depth == 0 && c == '=' && key.is_none() {
            key = Some(cur.trim().trim_matches('"').to_owned());
            cur.clear();
            continue;
        }
        if !in_str && depth == 0 && c == ';' {
            if let Some(k) = key.take() {
                map.insert(k, cur.trim().to_owned());
            }
            cur.clear();
            continue;
        }
        cur.push(c);
    }
    map
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').to_owned()
}

/// The regional settings out of `defaults read -g`.
#[must_use]
pub fn regional_of(out: &str) -> Regional {
    let g = top_level(out);
    let first_of_array = |v: &String| {
        v.trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split(',')
            .map(unquote)
            .find(|s| !s.is_empty())
    };
    let flag = |k: &str| g.get(k).map(|v| unquote(v) == "1");
    let hour_cycle = match (
        flag("AppleICUForce24HourTime"),
        flag("AppleICUForce12HourTime"),
    ) {
        (Some(true), _) => Some(24),
        (_, Some(true)) => Some(12),
        _ => None,
    };
    let first_weekday = g.get("AppleFirstWeekday").and_then(|d| {
        top_level(d)
            .get("gregorian")
            .and_then(|n| unquote(n).parse().ok())
    });
    Regional {
        language: g.get("AppleLanguages").and_then(first_of_array),
        locale: g.get("AppleLocale").map(|v| unquote(v)),
        hour_cycle,
        first_weekday,
        metric: flag("AppleMetricUnits"),
    }
}

impl SimctlClient {
    /// The regional settings on `udid`.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn regional(&self, udid: &str) -> Result<Regional, DeviceControlError> {
        let out = self.spawn_defaults(udid, &["read", "-g"]).await?;
        Ok(regional_of(&out))
    }

    async fn global(&self, udid: &str, args: &[&str]) -> Result<(), DeviceControlError> {
        let mut all = vec!["write", "-g"];
        all.extend_from_slice(args);
        self.spawn_defaults(udid, &all).await?;
        Ok(())
    }

    async fn forget_global(&self, udid: &str, key: &str) -> Result<(), DeviceControlError> {
        // a key that was never set is already forgotten
        match self.spawn_defaults(udid, &["delete", "-g", key]).await {
            Ok(_) | Err(DeviceControlError::NonZeroExit { .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// The preferred language (`en-US`, `ar`).
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn set_language(&self, udid: &str, tag: &str) -> Result<(), DeviceControlError> {
        self.global(udid, &["AppleLanguages", "-array", tag]).await
    }

    /// The region format, as a locale identifier (`en_US`).
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn set_region_locale(
        &self,
        udid: &str,
        locale: &str,
    ) -> Result<(), DeviceControlError> {
        self.global(udid, &["AppleLocale", "-string", locale]).await
    }

    /// 12- or 24-hour time forced, or the locale's own with `None`.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn set_hour_cycle(
        &self,
        udid: &str,
        hours: Option<u8>,
    ) -> Result<(), DeviceControlError> {
        self.forget_global(udid, "AppleICUForce24HourTime").await?;
        self.forget_global(udid, "AppleICUForce12HourTime").await?;
        match hours {
            Some(24) => {
                self.global(udid, &["AppleICUForce24HourTime", "-bool", "YES"])
                    .await
            }
            Some(_) => {
                self.global(udid, &["AppleICUForce12HourTime", "-bool", "YES"])
                    .await
            }
            None => Ok(()),
        }
    }

    /// The first day of the week, 1 (Sunday) to 7, or the region's with `None`.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn set_first_weekday(
        &self,
        udid: &str,
        day: Option<u8>,
    ) -> Result<(), DeviceControlError> {
        match day {
            Some(d) => {
                let d = d.to_string();
                self.global(
                    udid,
                    &["AppleFirstWeekday", "-dict", "gregorian", "-int", &d],
                )
                .await
            }
            None => self.forget_global(udid, "AppleFirstWeekday").await,
        }
    }

    /// Metric or US units, or the region's with `None`.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`.
    pub async fn set_metric(
        &self,
        udid: &str,
        metric: Option<bool>,
    ) -> Result<(), DeviceControlError> {
        match metric {
            Some(m) => {
                self.global(
                    udid,
                    &["AppleMetricUnits", "-bool", if m { "YES" } else { "NO" }],
                )
                .await?;
                self.global(
                    udid,
                    &[
                        "AppleMeasurementUnits",
                        "-string",
                        if m { "Centimeters" } else { "Inches" },
                    ],
                )
                .await
            }
            None => {
                self.forget_global(udid, "AppleMetricUnits").await?;
                self.forget_global(udid, "AppleMeasurementUnits").await
            }
        }
    }

    /// The languages `bundle` set for itself (its own `AppleLanguages`),
    /// empty when it follows the device.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`, other than the app having none.
    pub async fn app_languages(
        &self,
        udid: &str,
        bundle: &str,
    ) -> Result<Vec<String>, DeviceControlError> {
        match self
            .spawn_defaults(udid, &["read", bundle, "AppleLanguages"])
            .await
        {
            Ok(out) => Ok(out
                .trim()
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split(',')
                .map(unquote)
                .filter(|s| !s.is_empty())
                .collect()),
            Err(DeviceControlError::NonZeroExit { .. }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// `light` or `dark`.
    ///
    /// # Errors
    ///
    /// What stopped `simctl ui`.
    pub async fn appearance(&self, udid: &str) -> Result<String, DeviceControlError> {
        Ok(simctl_run(&["ui", udid, "appearance"])
            .await?
            .trim()
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_regional_keys_are_read_out_of_a_global_domain() {
        let out = r#"{
    AKLastLocale = "en_US";
    AppleFirstWeekday =     {
        gregorian = 2;
    };
    AppleICUForce24HourTime = 1;
    AppleLanguages =     (
        "ja-JP",
        en
    );
    AppleLocale = "ja_JP";
    AppleMetricUnits = 0;
    NSInterfaceStyle = macintosh;
}"#;
        let r = regional_of(out);
        assert_eq!(r.language.as_deref(), Some("ja-JP"));
        assert_eq!(r.locale.as_deref(), Some("ja_JP"));
        assert_eq!(r.hour_cycle, Some(24));
        assert_eq!(r.first_weekday, Some(2));
        assert_eq!(r.metric, Some(false));
    }

    #[test]
    fn a_domain_without_them_follows_its_defaults() {
        let r = regional_of("{\n    AKLastLocale = \"en_US\";\n}\n");
        assert_eq!(r, Regional::default());
    }
}

//! An emulator's user settings beyond accessibility, read in one shell and
//! changed one at a time: animation scales, display size, language and
//! region, hour cycle, time zone, layout direction and appearance.
//!
//! Each is the system's own setting, so an app sees it as it would on a
//! phone a person changed in Settings.

use std::collections::BTreeMap;

use crate::{AdbClient, AdbError};

/// The three animator scales, by their `settings global` names.
pub const ANIMATION_SCALES: [&str; 3] = [
    "window_animation_scale",
    "transition_animation_scale",
    "animator_duration_scale",
];

/// Every setting as read: `namespace.key` for `settings` rows, and
/// `density`, `locale`, `timezone`, `night` for the rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read(pub BTreeMap<String, String>);

impl Read {
    /// The value under `key`, `None` when unset (`null`) or not read.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty() && *v != "null")
    }
}

/// The shell that reads everything: one `adb shell`, not one per setting.
const READ_ALL: &str = "for ns in global system secure; do settings list $ns | sed \"s/^/$ns./\"; done; \
     echo \"density=$(wm density | tail -1)\"; \
     echo \"locale=$(cmd locale get-device-locale)\"; \
     echo \"timezone=$(getprop persist.sys.timezone)\"; \
     echo \"night=$(cmd uimode night)\"; \
     echo \"rtl=$(getprop debug.force_rtl)\"";

/// `key=value` lines into a map; a line without `=` is skipped.
fn parse(out: &str) -> Read {
    Read(
        out.lines()
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            .collect(),
    )
}

/// `wm density`'s last line: `Override density: 560` or `Physical density: 420`.
#[must_use]
pub fn density_of(line: &str) -> Option<u32> {
    line.rsplit(':').next()?.trim().parse().ok()
}

/// `cmd uimode night`'s answer: `Night mode: yes|no|auto|custom`.
#[must_use]
pub fn night_of(line: &str) -> Option<&str> {
    line.rsplit(':').next().map(str::trim)
}

impl AdbClient {
    /// Every setting on `serial`, in one shell.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn settings(&self, serial: &str) -> Result<Read, AdbError> {
        // one word: adb joins its arguments into the line the device's
        // shell reads, so the script goes as that line
        let script = format!("{READ_ALL}; {}", crate::device_state::READ_STATE);
        Ok(parse(&self.shell(serial, &[&script]).await?))
    }

    pub(crate) async fn put_setting(
        &self,
        serial: &str,
        ns: &str,
        key: &str,
        value: Option<&str>,
    ) -> Result<(), AdbError> {
        let args: Vec<&str> = match value {
            Some(v) => vec!["settings", "put", ns, key, v],
            None => vec!["settings", "delete", ns, key],
        };
        self.shell(serial, &args).await?;
        Ok(())
    }

    /// One animator scale (`window_animation_scale` …), `0` to `10`.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_animation_scale(
        &self,
        serial: &str,
        key: &str,
        scale: f64,
    ) -> Result<(), AdbError> {
        self.put_setting(serial, "global", key, Some(&scale.to_string()))
            .await
    }

    /// The display density, or the screen's own with `None`.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_density(&self, serial: &str, dpi: Option<u32>) -> Result<(), AdbError> {
        let value = dpi.map_or_else(|| "reset".to_owned(), |d| d.to_string());
        self.shell(serial, &["wm", "density", &value]).await?;
        Ok(())
    }

    /// The device's language and region, as a BCP 47 tag (`en-US`); an app
    /// sees it at once, without a restart.
    ///
    /// # Errors
    ///
    /// What stopped adb, or the tag the system refused.
    pub async fn set_locale(&self, serial: &str, tag: &str) -> Result<(), AdbError> {
        let out = self
            .shell(serial, &["cmd", "locale", "set-device-locale", tag])
            .await?;
        if out.contains("Error") || out.contains("Invalid") {
            return Err(AdbError::Malformed {
                subcommand: "cmd locale set-device-locale".into(),
                detail: out.trim().to_owned(),
            });
        }
        Ok(())
    }

    /// 12- or 24-hour time, or the locale's own with `None`.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_hour_cycle(&self, serial: &str, hours: Option<u8>) -> Result<(), AdbError> {
        let v = hours.map(|h| h.to_string());
        self.put_setting(serial, "system", "time_12_24", v.as_deref())
            .await
    }

    /// The time zone, by IANA name (`Asia/Tokyo`).
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_time_zone(&self, serial: &str, zone: &str) -> Result<(), AdbError> {
        self.shell(serial, &["cmd", "alarm", "set-timezone", zone])
            .await?;
        Ok(())
    }

    /// Right-to-left layout forced for every app (the developer option).
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_force_rtl(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let v = if on { "1" } else { "0" };
        // what Settings' developer option writes: the setting, and the
        // property views read their direction from
        self.put_setting(serial, "global", "debug.force_rtl", Some(v))
            .await?;
        self.shell(serial, &["setprop", "debug.force_rtl", v])
            .await?;
        // views read it when the configuration changes; a locale set to
        // itself is the change that makes running apps lay out again
        let now = self
            .shell(serial, &["cmd", "locale", "get-device-locale"])
            .await?;
        self.set_locale(serial, now.trim()).await
    }

    /// Dark or light, fixed: `yes` (dark), `no` (light), or `auto` (the
    /// schedule).
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_night(&self, serial: &str, mode: &str) -> Result<(), AdbError> {
        self.shell(serial, &["cmd", "uimode", "night", mode])
            .await?;
        Ok(())
    }

    /// Lay the emulator so that `rotation` (0–3, counted from its natural
    /// orientation, as `Surface.ROTATION_*`) is the way up: its gravity
    /// sensor reads accordingly, as if the device had been turned, so an
    /// activity that follows the sensor (`sensorLandscape`, `fullSensor`)
    /// turns too, whatever rotation the user locked. Measured on an API 36
    /// emulator with auto-rotate on: 0 is (0, g, 0), 1 is (g, 0, 0), 3 is
    /// (-g, 0, 0); 2, the one left, is (0, -g, 0).
    ///
    /// # Errors
    ///
    /// A serial that names no emulator, or a console that would not answer.
    pub async fn lay_for_rotation(&self, serial: &str, rotation: u8) -> Result<(), AdbError> {
        const G: f64 = 9.806_65;
        let (x, y) = match rotation % 4 {
            0 => (0.0, G),
            1 => (G, 0.0),
            2 => (0.0, -G),
            _ => (-G, 0.0),
        };
        let port: u16 = serial
            .strip_prefix("emulator-")
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| AdbError::Malformed {
                subcommand: "emu sensor".into(),
                detail: format!("{serial} is not an emulator's serial"),
            })?;
        let command = format!("sensor set acceleration {x}:{y}:0");
        tokio::task::spawn_blocking(move || crate::server::console(port, &[command.as_str()]))
            .await
            .map_err(|e| AdbError::Malformed {
                subcommand: "emu sensor".into(),
                detail: e.to_string(),
            })?
            .map(|_| ())
            .map_err(|e| AdbError::Malformed {
                subcommand: "emu sensor".into(),
                detail: e.to_string(),
            })
    }

    /// Lay the emulator for a turn counted in quarter turns from portrait
    /// (0 portrait, 1 landscape-left, 2 upside down, 3 landscape-right), as
    /// the runner counts: a screen that is landscape at rest starts a
    /// quarter turn on, so its rotation is one less.
    ///
    /// # Errors
    ///
    /// As [`Self::lay_for_rotation`], or what stopped adb reading the size.
    pub async fn lay_for_turn(&self, serial: &str, from_portrait: u8) -> Result<(), AdbError> {
        let rotation = if self.natural_is_landscape(serial).await? {
            (from_portrait + 3) % 4
        } else {
            from_portrait % 4
        };
        self.lay_for_rotation(serial, rotation).await
    }

    /// Whether the emulator's screen is wider than tall at rest.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn natural_is_landscape(&self, serial: &str) -> Result<bool, AdbError> {
        let out = self.shell(serial, &["wm", "size"]).await?;
        // "Physical size: 1080x2400"
        let size = out
            .lines()
            .next()
            .and_then(|l| l.rsplit(':').next())
            .unwrap_or("")
            .trim();
        let (w, h) = size.split_once('x').unwrap_or(("0", "0"));
        Ok(w.parse::<u32>().unwrap_or(0) > h.parse::<u32>().unwrap_or(0))
    }

    /// The locales `package` set for itself, overriding the device's; empty
    /// when it follows the device.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn app_locales(&self, serial: &str, package: &str) -> Result<String, AdbError> {
        let out = self
            .shell(serial, &["cmd", "locale", "get-app-locales", package])
            .await?;
        // "Locales for <pkg> for user 0 are [ja-JP]"
        Ok(out
            .rsplit_once('[')
            .and_then(|(_, r)| r.split_once(']'))
            .map(|(l, _)| l.trim().to_owned())
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_shell_s_lines_read_by_namespace_and_name() {
        let r = parse(
            "global.window_animation_scale=0.5\nsystem.time_12_24=null\n\
             secure.x=\ndensity=Override density: 560\nnot a row\n",
        );
        assert_eq!(r.get("global.window_animation_scale"), Some("0.5"));
        assert_eq!(r.get("system.time_12_24"), None, "null is unset");
        assert_eq!(r.get("secure.x"), None, "empty is unset");
        assert_eq!(r.get("density").and_then(density_of), Some(560));
    }

    #[test]
    fn density_and_night_are_read_off_their_lines() {
        assert_eq!(density_of("Physical density: 420"), Some(420));
        assert_eq!(density_of("garbage"), None);
        assert_eq!(night_of("Night mode: auto"), Some("auto"));
    }
}

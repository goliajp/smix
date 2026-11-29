//! An emulator's accessibility settings, as the apps on it read them.
//!
//! The screen reader and Switch Control are the system's own services —
//! TalkBack and Switch Access — turned on in the enabled-services list, so
//! an app sees them exactly as it would on a phone
//! (`AccessibilityManager.isTouchExplorationEnabled` for TalkBack). Reduce
//! Motion is the system's "Remove animations": the three animator scales
//! at 0. A touch smix sends still goes in as a touch with TalkBack on: it
//! is injected past touch exploration, not through it.

use crate::{AdbClient, AdbError};

/// TalkBack's service, as the enabled-services list names it.
pub const TALKBACK: &str = "com.google.android.marvin.talkback/.TalkBackService";
/// Switch Access's service, as the enabled-services list names it.
pub const SWITCH_ACCESS: &str =
    "com.google.android.accessibility.switchaccess/com.android.switchaccess.SwitchAccessService";
/// The animator scales "Remove animations" sets to 0.
pub const ANIMATION_SCALES: [&str; 3] = [
    "window_animation_scale",
    "transition_animation_scale",
    "animator_duration_scale",
];

/// An accessibility switch an emulator has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// TalkBack.
    ScreenReader,
    /// Switch Access.
    SwitchControl,
    /// Remove animations.
    ReduceMotion,
    /// Bold text (`font_weight_adjustment` 300).
    BoldText,
    /// High-contrast text.
    IncreaseContrast,
}

impl Switch {
    /// The accessibility service it starts, for the two that are services.
    #[must_use]
    pub fn service(self) -> Option<&'static str> {
        match self {
            Self::ScreenReader => Some(TALKBACK),
            Self::SwitchControl => Some(SWITCH_ACCESS),
            _ => None,
        }
    }
}

/// Every switch and the text size, as read.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Each switch, on or off.
    pub switches: Vec<(Switch, bool)>,
    /// `font_scale`: 1.0 is the default size.
    pub text_scale: f64,
}

/// A component in its full spelling: `pkg/.Svc` is `pkg/pkg.Svc`, as the
/// system writes it when a service is turned on in Settings.
fn full(component: &str) -> String {
    match component.trim().split_once('/') {
        Some((pkg, cls)) if cls.starts_with('.') => format!("{pkg}/{pkg}{cls}"),
        _ => component.trim().to_owned(),
    }
}

/// The enabled-services list with `service` in it or out of it; the
/// services already there stay, in their order.
#[must_use]
pub fn with_service(list: &str, service: &str, on: bool) -> String {
    let mut kept: Vec<&str> = list
        .split(':')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "null" && full(s) != full(service))
        .collect();
    if on {
        kept.push(service);
    }
    kept.join(":")
}

/// Whether `list` holds `service`.
#[must_use]
pub fn lists(list: &str, service: &str) -> bool {
    list.split(':').any(|s| full(s) == full(service))
}

impl AdbClient {
    async fn setting(&self, serial: &str, ns: &str, key: &str) -> Result<String, AdbError> {
        Ok(self
            .shell(serial, &["settings", "get", ns, key])
            .await?
            .trim()
            .to_owned())
    }

    async fn put(&self, serial: &str, ns: &str, key: &str, value: &str) -> Result<(), AdbError> {
        self.shell(serial, &["settings", "put", ns, key, value])
            .await?;
        Ok(())
    }

    /// Every accessibility switch on `serial` and its text scale.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn accessibility(&self, serial: &str) -> Result<State, AdbError> {
        let services = self
            .setting(serial, "secure", "enabled_accessibility_services")
            .await?;
        let mut scales_off = true;
        for key in ANIMATION_SCALES {
            let v = self.setting(serial, "global", key).await?;
            scales_off &= v.parse::<f64>().is_ok_and(|s| s == 0.0);
        }
        let bold = self
            .setting(serial, "secure", "font_weight_adjustment")
            .await?;
        let contrast = self
            .setting(serial, "secure", "high_text_contrast_enabled")
            .await?;
        let scale = self.setting(serial, "system", "font_scale").await?;
        Ok(State {
            switches: vec![
                (Switch::ScreenReader, lists(&services, TALKBACK)),
                (Switch::SwitchControl, lists(&services, SWITCH_ACCESS)),
                (Switch::ReduceMotion, scales_off),
                (Switch::BoldText, bold.parse::<i32>().is_ok_and(|w| w > 0)),
                (Switch::IncreaseContrast, contrast == "1"),
            ],
            text_scale: scale.parse().unwrap_or(1.0),
        })
    }

    /// Whether the system image carries `service`'s package.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn has_service(&self, serial: &str, service: &str) -> Result<bool, AdbError> {
        let package = service.split('/').next().unwrap_or(service);
        let listed = self
            .shell(serial, &["pm", "list", "packages", package])
            .await?;
        Ok(listed
            .lines()
            .any(|l| l.trim() == format!("package:{package}")))
    }

    /// Turn `switch` on or off on `serial`.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_accessibility(
        &self,
        serial: &str,
        switch: Switch,
        on: bool,
    ) -> Result<(), AdbError> {
        if let Some(service) = switch.service() {
            let list = self
                .setting(serial, "secure", "enabled_accessibility_services")
                .await?;
            let next = with_service(&list, service, on);
            if next.is_empty() {
                self.shell(
                    serial,
                    &[
                        "settings",
                        "delete",
                        "secure",
                        "enabled_accessibility_services",
                    ],
                )
                .await?;
            } else {
                self.put(serial, "secure", "enabled_accessibility_services", &next)
                    .await?;
            }
            let enabled = if next.is_empty() { "0" } else { "1" };
            return self
                .put(serial, "secure", "accessibility_enabled", enabled)
                .await;
        }
        match switch {
            Switch::ReduceMotion => {
                for key in ANIMATION_SCALES {
                    self.put(serial, "global", key, if on { "0" } else { "1" })
                        .await?;
                }
                Ok(())
            }
            Switch::BoldText => {
                self.put(
                    serial,
                    "secure",
                    "font_weight_adjustment",
                    if on { "300" } else { "0" },
                )
                .await
            }
            Switch::IncreaseContrast => {
                self.put(
                    serial,
                    "secure",
                    "high_text_contrast_enabled",
                    if on { "1" } else { "0" },
                )
                .await
            }
            Switch::ScreenReader | Switch::SwitchControl => unreachable!("services above"),
        }
    }

    /// Wait for touch exploration to read `on`: TalkBack turns it on once it
    /// has started, and it is what apps ask (`isTouchExplorationEnabled`).
    /// Measured on an API 36 emulator, within a second of the setting.
    ///
    /// # Errors
    ///
    /// What stopped adb, or touch exploration still otherwise after 5 s.
    pub async fn await_touch_exploration(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let want = if on { "1" } else { "0" };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let looked = std::time::Instant::now();
            let now = self
                .setting(serial, "secure", "touch_exploration_enabled")
                .await?;
            if now == want {
                return Ok(());
            }
            if looked >= deadline {
                return Err(AdbError::Malformed {
                    subcommand: "settings get secure touch_exploration_enabled".into(),
                    detail: format!(
                        "TalkBack was turned {} and touch exploration still reads {now} after 5 s",
                        if on { "on" } else { "off" }
                    ),
                });
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }

    /// Set the text scale on `serial` (`font_scale`; 1.0 is the default).
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_text_scale(&self, serial: &str, scale: f64) -> Result<(), AdbError> {
        self.put(serial, "system", "font_scale", &scale.to_string())
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_is_added_and_removed_and_the_others_stay_in_order() {
        let other = "com.example/.Other";
        assert_eq!(with_service("null", TALKBACK, true), TALKBACK);
        assert_eq!(
            with_service(other, TALKBACK, true),
            format!("{other}:{TALKBACK}")
        );
        assert_eq!(
            with_service(&format!("{other}:{TALKBACK}"), TALKBACK, false),
            other
        );
        assert_eq!(
            with_service(TALKBACK, TALKBACK, true),
            TALKBACK,
            "listed once"
        );
        assert_eq!(with_service(TALKBACK, TALKBACK, false), "");
    }

    #[test]
    fn talkback_turned_on_in_settings_is_the_same_service() {
        let settings =
            "com.google.android.marvin.talkback/com.google.android.marvin.talkback.TalkBackService";
        assert!(lists(settings, TALKBACK));
        assert_eq!(with_service(settings, TALKBACK, false), "");
    }

    #[test]
    fn a_list_is_read_by_whole_names() {
        assert!(lists(&format!("a/.B:{TALKBACK}"), TALKBACK));
        assert!(!lists(
            "com.google.android.marvin.talkback/.TalkBackServiceX",
            TALKBACK
        ));
        assert!(!lists("null", TALKBACK));
    }
}

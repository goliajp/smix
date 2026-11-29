//! A simulator's accessibility settings, as the apps on it read them.
//!
//! Each switch is a preference in `com.apple.Accessibility`, except
//! increased contrast and the text size, which `simctl ui` sets. A running
//! app reads a written preference at once, through the same
//! `UIAccessibility` calls it would use on a phone: measured from an app
//! on the simulator, no restart and no notification needed. The screen
//! reader and Switch Control are the exception in kind, not in mechanism:
//! the simulator runs neither, so an app reads them as on while nothing
//! speaks or scans.

use std::collections::BTreeMap;

use crate::{DeviceControlError, SimctlClient, simctl_run};

/// The preferences domain the switches live in.
pub const DOMAIN: &str = "com.apple.Accessibility";

/// The text sizes `simctl ui content_size` takes, smallest first.
pub const TEXT_SIZES: &[&str] = &[
    "extra-small",
    "small",
    "medium",
    "large",
    "extra-large",
    "extra-extra-large",
    "extra-extra-extra-large",
    "accessibility-medium",
    "accessibility-large",
    "accessibility-extra-large",
    "accessibility-extra-extra-large",
    "accessibility-extra-extra-extra-large",
];

/// An accessibility switch a simulator has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// VoiceOver as apps see it (`UIAccessibility.isVoiceOverRunning`).
    ScreenReader,
    /// Switch Control as apps see it (`isSwitchControlRunning`).
    SwitchControl,
    /// Reduce Motion (`isReduceMotionEnabled`).
    ReduceMotion,
    /// Reduce Transparency (`isReduceTransparencyEnabled`).
    ReduceTransparency,
    /// Bold Text (`isBoldTextEnabled`).
    BoldText,
    /// Increase Contrast (`isDarkerSystemColorsEnabled`).
    IncreaseContrast,
}

/// Every switch, in the order they are listed.
pub const ALL_SWITCHES: [Switch; 6] = [
    Switch::ScreenReader,
    Switch::SwitchControl,
    Switch::ReduceMotion,
    Switch::ReduceTransparency,
    Switch::BoldText,
    Switch::IncreaseContrast,
];

impl Switch {
    /// The preference that holds it, or `None` for one `simctl ui` sets.
    #[must_use]
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::ScreenReader => Some("VoiceOverTouchEnabled"),
            Self::SwitchControl => Some("AssistiveTouchScannerEnabled"),
            Self::ReduceMotion => Some("ReduceMotionEnabled"),
            Self::ReduceTransparency => Some("EnhancedBackgroundContrastEnabled"),
            Self::BoldText => Some("EnhancedTextLegibilityEnabled"),
            Self::IncreaseContrast => None,
        }
    }
}

/// Every switch and the text size, as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// Each switch, on or off.
    pub switches: Vec<(Switch, bool)>,
    /// The text size, as `simctl ui content_size` names it.
    pub text_size: String,
}

/// `Key = 1;` lines of `defaults read <domain>`, as booleans. A key the
/// domain does not hold is off.
pub(crate) fn parse_domain(out: &str) -> BTreeMap<String, bool> {
    out.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().strip_suffix(';')?.split_once(" = ")?;
            Some((k.trim().to_owned(), v.trim() == "1"))
        })
        .collect()
}

impl SimctlClient {
    /// Every accessibility switch on `udid` and its text size.
    ///
    /// # Errors
    ///
    /// What stopped `defaults` or `simctl ui`.
    pub async fn accessibility(&self, udid: &str) -> Result<State, DeviceControlError> {
        // a domain nothing has written yet reads as "does not exist": all off
        let prefs = match self.spawn_defaults(udid, &["read", DOMAIN]).await {
            Ok(out) => parse_domain(&out),
            Err(DeviceControlError::NonZeroExit { .. }) => BTreeMap::new(),
            Err(e) => return Err(e),
        };
        let contrast = simctl_run(&["ui", udid, "increase_contrast"]).await?;
        let text_size = simctl_run(&["ui", udid, "content_size"]).await?;
        let switches = [
            Switch::ScreenReader,
            Switch::SwitchControl,
            Switch::ReduceMotion,
            Switch::ReduceTransparency,
            Switch::BoldText,
            Switch::IncreaseContrast,
        ]
        .into_iter()
        .map(|s| {
            let on = match s.key() {
                Some(k) => prefs.get(k).copied().unwrap_or(false),
                None => contrast.trim() == "enabled",
            };
            (s, on)
        })
        .collect();
        Ok(State {
            switches,
            text_size: text_size.trim().to_owned(),
        })
    }

    /// Turn `switch` on or off on `udid`.
    ///
    /// # Errors
    ///
    /// What stopped `defaults` or `simctl ui`.
    pub async fn set_accessibility(
        &self,
        udid: &str,
        switch: Switch,
        on: bool,
    ) -> Result<(), DeviceControlError> {
        match switch.key() {
            Some(key) => {
                let value = if on { "YES" } else { "NO" };
                self.spawn_defaults(udid, &["write", DOMAIN, key, "-bool", value])
                    .await?;
            }
            None => {
                let value = if on { "enabled" } else { "disabled" };
                simctl_run(&["ui", udid, "increase_contrast", value]).await?;
            }
        }
        Ok(())
    }

    /// Set the text size on `udid`, one of [`TEXT_SIZES`].
    ///
    /// # Errors
    ///
    /// What stopped `simctl ui`.
    pub async fn set_text_size(&self, udid: &str, size: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["ui", udid, "content_size", size]).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_domain_read_gives_each_key_and_an_absent_one_is_off() {
        let out = "{\n    AssistiveTouchScannerEnabled = 0;\n    ReduceMotionEnabled = 1;\n    \
                   SomeString = \"x\";\n}\n";
        let prefs = parse_domain(out);
        assert_eq!(prefs.get("ReduceMotionEnabled"), Some(&true));
        assert_eq!(prefs.get("AssistiveTouchScannerEnabled"), Some(&false));
        assert_eq!(prefs.get("SomeString"), Some(&false));
        assert_eq!(prefs.get("VoiceOverTouchEnabled"), None);
    }
}

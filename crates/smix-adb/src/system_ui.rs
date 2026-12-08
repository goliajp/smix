//! Android system navigation and the appearance reported to applications.

use crate::AdbClient;
use std::time::{Duration, Instant};

/// A system navigation mode, as `Settings.Secure.NAVIGATION_MODE` numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    /// Back, home and overview buttons.
    ThreeButton,
    /// Only ever read: Android 12 took it out of Settings, so smix does
    /// not switch to it.
    TwoButton,
    /// Swipe gestures and the navigation handle.
    Gesture,
}

impl Navigation {
    /// The mode name printed by the CLI.
    pub fn as_str(self) -> &'static str {
        match self {
            Navigation::ThreeButton => "three-button",
            Navigation::TwoButton => "two-button",
            Navigation::Gesture => "gesture",
        }
    }

    fn overlay(self) -> &'static str {
        match self {
            Navigation::ThreeButton => "com.android.internal.systemui.navbar.threebutton",
            Navigation::TwoButton => "com.android.internal.systemui.navbar.twobutton",
            Navigation::Gesture => "com.android.internal.systemui.navbar.gestural",
        }
    }
}

impl AdbClient {
    /// Read the system navigation mode.
    pub async fn navigation_mode(&self, serial: &str) -> Result<Navigation, String> {
        let out = self
            .shell(serial, &["settings", "get", "secure", "navigation_mode"])
            .await
            .map_err(|e| e.to_string())?;
        mode_of_setting(&out).ok_or_else(|| {
            format!(
                "{serial}: navigation_mode reads {:?}, not 0, 1 or 2 — Android 10 and later keep one",
                out.trim()
            )
        })
    }

    /// Switches and returns the mode it found, once both the setting and the
    /// window manager's navigation bar have changed: SystemUI writes the
    /// setting about 0.1 s before the bar is laid out again (measured on a
    /// phone and a tablet emulator, API 36).
    pub async fn set_navigation_mode(
        &self,
        serial: &str,
        mode: Navigation,
    ) -> Result<Navigation, String> {
        if mode == Navigation::TwoButton {
            return Err("two-button navigation is read-only".into());
        }
        let was = self.navigation_mode(serial).await?;
        if was == mode {
            return Ok(was);
        }
        let before = self.navigation_bar_height(serial).await?;
        self.shell(
            serial,
            &[
                "cmd",
                "overlay",
                "enable-exclusive",
                "--category",
                mode.overlay(),
            ],
        )
        .await
        .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let (seen, height) = loop {
            // a read that began before the deadline still counts
            let looked = Instant::now();
            let seen = self.navigation_mode(serial).await?;
            let height = self.navigation_bar_height(serial).await?;
            if seen == mode && height.is_some() && height != before {
                return Ok(was);
            }
            if looked >= deadline {
                break (seen, height);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let px = |h: Option<i32>| h.map_or("no navigation bar".to_string(), |h| format!("{h} px"));
        Err(format!(
            "{serial}: asked for {} navigation, but after 10 s the setting reads {} and the \
         navigation bar is {} (it was {} before) — \
         `adb -s {serial} shell cmd overlay list` shows which navbar overlay is on",
            mode.as_str(),
            seen.as_str(),
            px(height),
            px(before),
        ))
    }

    async fn navigation_bar_height(&self, serial: &str) -> Result<Option<i32>, String> {
        self.shell(serial, &["dumpsys", "window"])
            .await
            .map(|dump| bar_height(&dump))
            .map_err(|e| e.to_string())
    }

    /// Sets the night mode and returns once the configuration apps are handed
    /// says so: `cmd uimode night` answers with the setting it stored, which is
    /// not yet the configuration a resumed activity redraws from.
    pub async fn set_night_mode(&self, serial: &str, night: bool) -> Result<(), String> {
        let word = if night { "yes" } else { "no" };
        self.set_night(serial, word)
            .await
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let seen = loop {
            // a read that began before the deadline still counts
            let looked = Instant::now();
            let config = self
                .shell(serial, &["am", "get-config"])
                .await
                .map_err(|e| e.to_string())?;
            let seen = night_of_config(&config);
            if seen == Some(night) {
                return Ok(());
            }
            if looked >= deadline {
                break seen;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let seen = match seen {
            Some(true) => "night",
            Some(false) => "notnight",
            None => "no night qualifier",
        };
        Err(format!(
            "{serial}: night mode set to {word}, but after 10 s the device configuration still reads {seen} \
         — `adb -s {serial} shell am get-config` shows what it has"
        ))
    }
}

/// `settings get secure navigation_mode` — `null` where the key was never
/// written.
fn mode_of_setting(out: &str) -> Option<Navigation> {
    match out.trim() {
        "0" => Some(Navigation::ThreeButton),
        "1" => Some(Navigation::TwoButton),
        "2" => Some(Navigation::Gesture),
        _ => None,
    }
}

/// Height in pixels of the first `type=navigationBars` inset source in
/// `dumpsys window`, e.g. `type=navigationBars frame=[0,2208][1080,2340]`.
fn bar_height(out: &str) -> Option<i32> {
    let at = out.find("type=navigationBars frame=[")?;
    let rest = &out[at + "type=navigationBars frame=[".len()..];
    let (top_left, rest) = rest.split_once("][")?;
    let (bottom_right, _) = rest.split_once(']')?;
    let top: i32 = top_left.split_once(',')?.1.parse().ok()?;
    let bottom: i32 = bottom_right.split_once(',')?.1.parse().ok()?;
    Some(bottom - top)
}

/// The night qualifier of `am get-config`'s `config:` line, e.g.
/// `config: mcc310-…-port-night-xhdpi-…-v36`.
fn night_of_config(out: &str) -> Option<bool> {
    let line = out.lines().find_map(|l| l.trim().strip_prefix("config:"))?;
    line.trim().split('-').find_map(|q| match q {
        "night" => Some(true),
        "notnight" => Some(false),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    // read off emulator-5554 (sim-smix-android-01, API 36) in each mode
    const GESTURE: &str = "    mHasBottomNavigationBar=true\n        InsetsSource id=ed220001 type=navigationBars frame=[0,2274][1080,2340] visible=true flags=SUPPRESS_SCRIM|ANIMATE_RESIZING sideHint=BOTTOM boundingRects=null\n        InsetsSource id=ed220001 type=navigationBars frame=[0,0][0,0] visible=false\n";
    const THREE: &str = "        InsetsSource id=ed220001 type=navigationBars frame=[0,2208][1080,2340] visible=true flags=SUPPRESS_SCRIM|ANIMATE_RESIZING sideHint=BOTTOM boundingRects=null\n";

    #[test]
    fn the_bar_height_comes_from_the_first_navigation_bar_source() {
        assert_eq!(bar_height(GESTURE), Some(66));
        assert_eq!(bar_height(THREE), Some(132));
        assert_eq!(bar_height("type=statusBars frame=[0,0][1080,136]\n"), None);
        assert_eq!(bar_height("type=navigationBars frame=[0,2208]["), None);
    }

    #[test]
    fn the_setting_reads_as_its_three_modes_and_nothing_else() {
        assert_eq!(mode_of_setting("0\n"), Some(Navigation::ThreeButton));
        assert_eq!(mode_of_setting("1\n"), Some(Navigation::TwoButton));
        assert_eq!(mode_of_setting("2\n"), Some(Navigation::Gesture));
        assert_eq!(mode_of_setting("null\n"), None);
        assert_eq!(mode_of_setting("3\n"), None);
    }

    // read off emulator-5584, API 36, before and after `cmd uimode night yes`
    const DAY: &str = "config: mcc310-mnc260-en-rUS-ldltr-sw800dp-w800dp-h1280dp-xlarge-notlong-notround-nowidecg-lowdr-port-notnight-xhdpi-finger-keysexposed-qwerty-navexposed-dpad-2560x1600-v36\nabi: arm64-v8a\n";
    const NIGHT: &str = "config: mcc310-mnc260-en-rUS-ldltr-sw800dp-w800dp-h1280dp-xlarge-notlong-notround-nowidecg-lowdr-port-night-xhdpi-finger-keysexposed-qwerty-navexposed-dpad-2560x1600-v36\nabi: arm64-v8a\n";

    #[test]
    fn the_night_qualifier_is_read_from_the_config_line() {
        assert_eq!(night_of_config(DAY), Some(false));
        assert_eq!(night_of_config(NIGHT), Some(true));
        assert_eq!(night_of_config("abi: arm64-v8a\n"), None);
        // a word elsewhere on the line is not the qualifier
        assert_eq!(night_of_config("config: en-rUS-nightly-v36\n"), None);
    }
}

//! Android system navigation.

use crate::{AdbClient, AdbError};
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

/// Why the navigation mode was not read, or a switch not sent.
#[derive(Debug, thiserror::Error)]
pub enum NavigationError {
    /// `adb` failed.
    #[error("{0}")]
    Adb(#[from] AdbError),
    /// The device answered with something that is not a mode.
    #[error(
        "{serial}: navigation_mode reads {read:?}, not 0, 1 or 2 — Android 10 and later keep one"
    )]
    NotAMode {
        /// The device asked.
        serial: String,
        /// What the setting read, trimmed.
        read: String,
    },
    /// The mode asked for is one smix only reads.
    #[error("two-button navigation is read-only")]
    TwoButtonIsReadOnly,
}

/// What [`AdbClient::set_navigation_mode`] found and left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    /// The mode in use before the switch.
    pub was: Navigation,
    /// `None` once the setting and the navigation bar read as asked;
    /// otherwise what was read instead, or why nothing could be.
    pub not_as_asked: Option<NotSwitched>,
}

/// What was read when the setting and the navigation bar did not read as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSwitched {
    /// One of the reads failed.
    Unread(String),
    /// The setting and the navigation bar read otherwise at the bound.
    ReadsOtherwise {
        /// The navigation mode that was read.
        setting: Navigation,
        /// The height in pixels, or no navigation bar.
        bar_px: Option<i32>,
        /// What was read and what was asked.
        why: String,
    },
    /// The setting and the navigation bar read two things at the last two
    /// looks, neither of them what was asked for.
    StillChanging {
        /// The mode and the bar's height at the look before the last.
        older: (Navigation, Option<i32>),
        /// The mode and the bar's height read last.
        newer: (Navigation, Option<i32>),
        /// What was read at both and what was asked.
        why: String,
    },
}

/// What the last two looks came to when the time was up: `serial` and the
/// `mode` asked for, and how high the bar was before the switch.
fn at_the_bound(
    (serial, mode, before): (&str, Navigation, Option<i32>),
    newer: (Navigation, Option<i32>),
    older: Option<(Navigation, Option<i32>)>,
) -> NotSwitched {
    let px = |h: Option<i32>| h.map_or("no navigation bar".to_string(), |h| format!("{h} px"));
    let reads = |(setting, bar): (Navigation, Option<i32>)| {
        format!(
            "the setting reads {} and the navigation bar is {}",
            setting.as_str(),
            px(bar)
        )
    };
    let why = |read: String| {
        format!(
            "{serial}: asked for {} navigation, but after 10 s {read} (it was {} before) — \
             `adb -s {serial} shell cmd overlay list` shows which navbar overlay is on",
            mode.as_str(),
            px(before),
        )
    };
    match older {
        Some(older) if older == newer => NotSwitched::ReadsOtherwise {
            setting: newer.0,
            bar_px: newer.1,
            why: why(reads(newer)),
        },
        Some(older) => NotSwitched::StillChanging {
            older,
            newer,
            why: why(format!(
                "{} at one look and {} at the next",
                reads(older),
                reads(newer)
            )),
        },
        None => NotSwitched::Unread(why(format!(
            "{} (only the last look read it, so whether it still changes is not known)",
            reads(newer)
        ))),
    }
}

impl AdbClient {
    /// Read the system navigation mode.
    pub async fn navigation_mode(&self, serial: &str) -> Result<Navigation, NavigationError> {
        let out = self
            .shell(serial, &["settings", "get", "secure", "navigation_mode"])
            .await?;
        mode_of_setting(&out).ok_or_else(|| NavigationError::NotAMode {
            serial: serial.to_string(),
            read: out.trim().to_string(),
        })
    }

    /// Switches and returns the mode it found, once both the setting and the
    /// window manager's navigation bar have changed: SystemUI writes the
    /// setting about 0.1 s before the bar is laid out again (measured on a
    /// phone and a tablet emulator, API 36).
    ///
    /// # Errors
    ///
    /// What stopped the switch being sent. A switch that was sent and does
    /// not read as asked is [`Switched::not_as_asked`], not an error.
    pub async fn set_navigation_mode(
        &self,
        serial: &str,
        mode: Navigation,
    ) -> Result<Switched, NavigationError> {
        if mode == Navigation::TwoButton {
            return Err(NavigationError::TwoButtonIsReadOnly);
        }
        let was = self.navigation_mode(serial).await?;
        if was == mode {
            return Ok(Switched {
                was,
                not_as_asked: None,
            });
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
        .await?;
        let unread = |why: String| {
            Ok(Switched {
                was,
                not_as_asked: Some(NotSwitched::Unread(why)),
            })
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut previous = None;
        let not = loop {
            // a read that began before the deadline still counts
            let looked = Instant::now();
            let seen = match self.navigation_mode(serial).await {
                Ok(seen) => seen,
                Err(e) => return unread(format!("the setting could not be read back: {e}")),
            };
            let height = match self.navigation_bar_height(serial).await {
                Ok(height) => height,
                Err(e) => {
                    return unread(format!("the navigation bar could not be read back: {e}"));
                }
            };
            if seen == mode && height.is_some() && height != before {
                return Ok(Switched {
                    was,
                    not_as_asked: None,
                });
            }
            if looked >= deadline {
                break at_the_bound((serial, mode, before), (seen, height), previous);
            }
            previous = Some((seen, height));
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        Ok(Switched {
            was,
            not_as_asked: Some(not),
        })
    }

    async fn navigation_bar_height(&self, serial: &str) -> Result<Option<i32>, AdbError> {
        self.shell(serial, &["dumpsys", "window"])
            .await
            .map(|dump| bar_height(&dump))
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

    #[test]
    fn a_bar_and_a_mode_read_two_ways_at_the_last_two_looks_are_still_changing() {
        let asked = ("emulator-5998", Navigation::Gesture, Some(132));
        let (old, half) = (
            (Navigation::ThreeButton, Some(132)),
            (Navigation::Gesture, Some(132)),
        );
        let NotSwitched::ReadsOtherwise {
            setting,
            bar_px,
            why,
        } = at_the_bound(asked, half, Some(half))
        else {
            panic!("two looks that read the same are the answer")
        };
        assert_eq!((setting, bar_px), half);
        assert_eq!(
            why,
            "emulator-5998: asked for gesture navigation, but after 10 s the setting reads gesture \
             and the navigation bar is 132 px (it was 132 px before) — `adb -s emulator-5998 shell \
             cmd overlay list` shows which navbar overlay is on"
        );
        let NotSwitched::StillChanging { older, newer, why } = at_the_bound(asked, half, Some(old))
        else {
            panic!("two different looks are no answer")
        };
        assert_eq!((older, newer), (old, half));
        assert!(
            why.contains(
                "the setting reads three-button and the navigation bar is 132 px at one look and \
                 the setting reads gesture"
            ),
            "{why}"
        );
        assert!(matches!(
            at_the_bound(asked, half, None),
            NotSwitched::Unread(_)
        ));
    }
}

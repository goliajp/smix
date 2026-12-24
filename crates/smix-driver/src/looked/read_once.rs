//! The read-backs that answer at the first look that reads what was asked,
//! and the ones that read until it has stayed.
//!
//! Each read below can be undone by the device after the answer: a popup
//! asked again, a sticky service restarting the app it ended. A process read
//! gone is the one named like the app: what the app runs under another name
//! is not looked at. Seven of the ten were read on a device after a
//! `verified: true`. A popup on Android was seen undone within half a second,
//! and is read until it has stayed gone [`super::STAYS`]; the others read
//! once and say so in their result as `readOnce: true`. `hide-keyboard` on
//! Android is one of them although the keyboard was read up again: when it
//! came up, and why, is not known (see its cell). Two were not read after a
//! `verified: true` and read once too: `window-size` (the app at hand filled
//! the display and has no window size to set) and `sim launch` with a runner
//! up (no launch was verified in the rounds read). `sim wake` and `sim lock`
//! were read in part, and read once.

pub use crate::traits::Platform;

/// How a read-back answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadRule {
    /// What was asked must be read at every look for [`super::STAYS`].
    Stays,
    /// The first look that reads what was asked is the answer.
    Once,
}

/// A read-back whose answer can be undone after it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOnceAt {
    /// `hide-keyboard`: the keyboard read gone.
    HideKeyboard,
    /// `window-size`: the app's window read at the size asked for.
    WindowSize,
    /// `sim launch` with a runner up: on Android the app's window read and
    /// the app resumed, on iOS XCUITest's word for the app in front.
    SimLaunchWithRunner,
    /// MCP `smix_launch_app`: on iOS XCUITest's word for the app in front
    /// and its process listed, read before the session opens; on Android the
    /// read of [`Self::SimLaunchWithRunner`].
    McpLaunchApp,
    /// `system-popup-action`: the pressed popup read gone from the list.
    SystemPopupAction,
    /// `sim terminate` and MCP `smix_stop_app`: the process named like the
    /// app read gone.
    SimTerminate,
    /// `sim terminate --reclaim`: the process named like the app read gone.
    SimTerminateReclaim,
    /// `sim wake` and `sim lock`: the screen read awake or locked.
    WakeLock,
    /// `sim accessibility`: the setting as the app reads it.
    AccessibilityAppSide,
    /// `press-key`: the focus read moved.
    PressKeyFocus,
}

impl ReadOnceAt {
    /// Every read, in the order declared.
    pub const ALL: [Self; 10] = [
        Self::HideKeyboard,
        Self::WindowSize,
        Self::SimLaunchWithRunner,
        Self::McpLaunchApp,
        Self::SystemPopupAction,
        Self::SimTerminate,
        Self::SimTerminateReclaim,
        Self::WakeLock,
        Self::AccessibilityAppSide,
        Self::PressKeyFocus,
    ];

    /// How this read answers on `on`; `None` where the platform has no
    /// such read.
    #[must_use]
    pub const fn rule(self, on: Platform) -> Option<ReadRule> {
        use Platform::{Android, Ios};
        match (self, on) {
            // a popup asked again came back within 237 ms in 5 of 7 rounds
            (Self::SystemPopupAction, Android) => Some(ReadRule::Stays),
            // hidden within a second of being raised, the keyboard was up at the
            // first read after the answer; the cause is not known
            (Self::HideKeyboard, Android) => Some(ReadRule::Once),
            // in every round read, the app had handed over to another activity
            // before the answer, which was not verified; the MCP launch makes
            // the same read
            (Self::SimLaunchWithRunner | Self::McpLaunchApp, Android) => Some(ReadRule::Once),
            // XCUITest seeing the app in front is asked once: a second ask waits
            // up to 5 s more, and an app handing over after it is not looked for
            (Self::SimLaunchWithRunner, Ios) => Some(ReadRule::Once),
            // a sticky service brought the process back after 734 and 3731 ms
            (Self::SimTerminateReclaim, Android)
            | (Self::WindowSize, Android)
            | (Self::HideKeyboard | Self::McpLaunchApp | Self::SystemPopupAction, Ios)
            | (Self::SimTerminateReclaim | Self::PressKeyFocus, Ios)
            | (Self::SimTerminate | Self::AccessibilityAppSide, Ios | Android) => {
                Some(ReadRule::Once)
            }
            // read in part: an iOS lock held in the 4 rounds that could be judged,
            // with no control round to show a lost one is seen; an Android wake
            // held in 3; an Android screen was never read locked
            (Self::WakeLock, Ios | Android) => Some(ReadRule::Once),
            // the focus is read only through an iOS runner's keyboard state
            (Self::WindowSize, Ios) | (Self::PressKeyFocus, Android) => None,
        }
    }

    /// Whether a `verified: true` from this read on `on` says `readOnce`.
    #[must_use]
    pub const fn says_read_once(self, on: Platform) -> bool {
        matches!(self.rule(on), Some(ReadRule::Once))
    }

    /// The command, as the table of read-backs in the CLI guide names it.
    #[must_use]
    pub const fn command(self) -> &'static str {
        match self {
            Self::HideKeyboard => "hide-keyboard",
            Self::WindowSize => "window-size",
            Self::SimLaunchWithRunner => "sim launch (runner up)",
            Self::McpLaunchApp => "smix_launch_app",
            Self::SystemPopupAction => "system-popup-action",
            Self::SimTerminate => "sim terminate",
            Self::SimTerminateReclaim => "sim terminate --reclaim",
            Self::WakeLock => "sim wake / sim lock",
            Self::AccessibilityAppSide => "sim accessibility (app side)",
            Self::PressKeyFocus => "press-key (focus)",
        }
    }
}

impl ReadRule {
    /// How the table of read-backs in the CLI guide writes the rule.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Stays => "stays 0.5 s",
            Self::Once => "read once",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read added to the enum stops this compiling until it is in `ALL`
    /// at its place.
    #[test]
    fn all_holds_every_read_once_in_order() {
        let place = |at: ReadOnceAt| match at {
            ReadOnceAt::HideKeyboard => 0,
            ReadOnceAt::WindowSize => 1,
            ReadOnceAt::SimLaunchWithRunner => 2,
            ReadOnceAt::McpLaunchApp => 3,
            ReadOnceAt::SystemPopupAction => 4,
            ReadOnceAt::SimTerminate => 5,
            ReadOnceAt::SimTerminateReclaim => 6,
            ReadOnceAt::WakeLock => 7,
            ReadOnceAt::AccessibilityAppSide => 8,
            ReadOnceAt::PressKeyFocus => 9,
        };
        for (i, at) in ReadOnceAt::ALL.iter().enumerate() {
            assert_eq!(place(*at), i, "{at:?}");
        }
        assert_eq!(ReadOnceAt::ALL.len(), 10);
    }

    #[test]
    fn only_a_read_that_answers_once_says_so() {
        let saying: Vec<_> = ReadOnceAt::ALL
            .iter()
            .flat_map(|at| [(*at, Platform::Ios), (*at, Platform::Android)])
            .filter(|(at, on)| at.says_read_once(*on))
            .collect();
        // twenty cells: two no such read, one stays
        assert_eq!(saying.len(), 17, "{saying:?}");
        assert!(ReadOnceAt::SimLaunchWithRunner.says_read_once(Platform::Ios));
        assert!(!ReadOnceAt::SystemPopupAction.says_read_once(Platform::Android));
        assert!(ReadOnceAt::SystemPopupAction.says_read_once(Platform::Ios));
        assert!(ReadOnceAt::WakeLock.says_read_once(Platform::Ios));
    }
}

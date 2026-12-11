//! What the device's screen says about a runner whose automation sees no
//! application: each reading has its own remedy, so the screen is named
//! before the runner is blamed.

use smix_adb::Wakefulness;
use smix_adb::screen_state::ScreenState;

/// What the device's screen says about a runner whose automation sees no
/// application, read from what the device said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAppScreen {
    /// The device's system UI has no process.
    SystemUiDown,
    /// A system "isn't responding" dialog names this package.
    NotResponding(String),
    /// The display is off.
    Off(Wakefulness),
    /// The lock screen is showing over the app.
    Locked,
    /// A window of this package holds the focus in front of the app.
    Covered(String),
    /// The display is on and unlocked and nothing covers the app.
    OnAndUnlocked,
    /// Whether the display is on or locked could not be read.
    Unread,
}

/// [`NoAppScreen`] for what the device said.
#[must_use]
pub fn no_app_screen(screen: &ScreenState) -> NoAppScreen {
    if screen.system_ui_running == Some(false) {
        return NoAppScreen::SystemUiDown;
    }
    if let Some(app) = &screen.not_responding {
        return NoAppScreen::NotResponding(app.clone());
    }
    match (screen.wakefulness, screen.keyguard_showing) {
        (Some(w @ (Wakefulness::Asleep | Wakefulness::Dozing)), _) => NoAppScreen::Off(w),
        (Some(Wakefulness::Awake), Some(true)) => NoAppScreen::Locked,
        (Some(Wakefulness::Awake), Some(false)) => match screen.covering() {
            Some(by) => NoAppScreen::Covered(by.to_string()),
            None => NoAppScreen::OnAndUnlocked,
        },
        // awake with the lock screen unread, or the display's state unread
        (Some(Wakefulness::Awake), None) | (None, Some(true) | Some(false) | None) => {
            NoAppScreen::Unread
        }
    }
}

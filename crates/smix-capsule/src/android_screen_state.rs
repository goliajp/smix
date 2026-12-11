//! Why an Android runner that answers `/health` sees no application.
//!
//! "No readable application window" has more than one cause, and the
//! remedies do not overlap. A display that is off draws nothing, and a
//! lock screen covers the app; restarting the instrumentation fixes
//! neither, and telling someone it will sends them round the same loop.
//! So the screen is read before the runner is blamed.

use smix_adb::Wakefulness;
pub(crate) use smix_adb::screen_state::{ScreenState, read};

/// The refusal `runner up` gives when a runner already answering finds a
/// screen that will not settle: only system UI on it. With the lock screen
/// showing, that is the whole story, and the way to open it is named; with
/// it not known to be up, the runner itself may be stuck.
pub fn unsettled_refusal(
    port: u16,
    serial: &str,
    why: &str,
    keyguard_showing: Option<bool>,
) -> String {
    if keyguard_showing == Some(true) {
        return format!(
            "port {port} answers /health, but the lock screen is showing: the app is behind \
             it, where the automation cannot read it. The runner is fine. Unlock the device \
             and bring the runner up again:\n  smix sim boot --device {serial} --unlock-pin <pin>\n\
             enters its PIN (or SMIX_UNLOCK_PIN) and dismisses a lock screen without one; it \
             answers once the lock screen is gone.\n(what was read: {why})"
        );
    }
    format!(
        "port {port} answers /health, but {why}.\n\n\
         If no lock screen is up, the runner itself is stuck; bring it back in place:\n  \
         smix runner up --device {serial} --platform android --force"
    )
}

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
    match screen {
        ScreenState {
            system_ui_running: Some(false),
            ..
        } => NoAppScreen::SystemUiDown,
        ScreenState {
            not_responding: Some(app),
            ..
        } => NoAppScreen::NotResponding(app.clone()),
        ScreenState {
            wakefulness: Some(w @ (Wakefulness::Asleep | Wakefulness::Dozing)),
            ..
        } => NoAppScreen::Off(*w),
        ScreenState {
            wakefulness: Some(Wakefulness::Awake),
            keyguard_showing: Some(true),
            ..
        } => NoAppScreen::Locked,
        ScreenState {
            wakefulness: Some(Wakefulness::Awake),
            keyguard_showing: Some(false),
            ..
        } => match screen.covering() {
            Some(by) => NoAppScreen::Covered(by.to_string()),
            None => NoAppScreen::OnAndUnlocked,
        },
        _ => NoAppScreen::Unread,
    }
}

/// The refusal `runner up` gives when the automation sees no application.
pub fn no_app_refusal(port: u16, serial: &str, why: &str, screen: ScreenState) -> String {
    let head =
        format!("the runner answers /health on {port} but its automation is not usable: {why}");
    match no_app_screen(&screen) {
        NoAppScreen::SystemUiDown => format!(
            "{head}\nThe device's system UI is not running: with no status bar, lock \
             screen or launcher surface there is nothing an app can be drawn under, \
             and the screen stays black. The runner was not at fault. Android does not bring \
             it back by itself once it has been killed after an error, and an \
             emulator's Quick Boot snapshot saves this state and restores it on the \
             next boot. Shut it down and start it cold:\n  \
             smix sim shutdown --device {serial}\n  \
             smix sim boot --device <its alias> --cold"
        ),
        NoAppScreen::NotResponding(app) => format!(
            "{head}\nA system \"{app} isn't responding\" dialog is covering the \
             screen. The runner was not at fault. Answer the dialog on the device (Wait or \
             Close app) and bring the runner up again."
        ),
        NoAppScreen::Off(w) => format!(
            "{head}\nThe display is off ({w:?}): nothing is drawn, so there is no \
             application window to read. The runner was not at fault. Wake the device and \
             bring the runner up again:\n  smix sim wake --device {serial}\n\
             smix does not turn a device's screen on by itself."
        ),
        NoAppScreen::Locked => format!(
            "{head}\nThe lock screen is showing: the app is behind it, where the \
             automation cannot read it. The runner was not at fault. Unlock the device and bring \
             the runner up again:\n  smix sim boot --device {serial} --unlock-pin <pin>\n\
             enters its PIN (or SMIX_UNLOCK_PIN) and dismisses a lock screen without one; \
             it answers once the lock screen is gone."
        ),
        NoAppScreen::Covered(by) => format!(
            "{head}\nA window of {by} holds the focus (the platform's focused window: \
             {}): a system dialog, or an input method's own screen, is in front of \
             the app, and the app's window cannot be read behind it. The runner was \
             not at fault. smix does not dismiss it: a BACK key would answer it for whoever \
             uses the device. Close it on the device and bring the runner up again.",
            screen.focus.as_deref().unwrap_or("not read"),
        ),
        NoAppScreen::OnAndUnlocked => format!(
            "{head}\nThe display is on and unlocked, so this is what a \
             crashed-and-restarted instrumentation looks like — the server is up, \
             `getWindows()` is not. Bring the runner up again:\n  \
             smix runner up --platform android --device {serial}"
        ),
        NoAppScreen::Unread => format!(
            "{head}\nsmix could not read whether the display is on or locked \
             (dumpsys power / window gave no answer), so the cause is not known: a \
             screen that is off or locked looks the same as a crashed \
             instrumentation from here. Check the device's screen; if it is on and \
             unlocked, bring the runner up again:\n  \
             smix runner up --platform android --device {serial}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_adb::screen_state::{
        parse_current_focus, parse_keyguard_showing, parse_not_responding,
    };

    #[test]
    fn a_runner_behind_the_lock_screen_is_told_how_to_open_it() {
        let r = unsettled_refusal(
            22095,
            "emulator-6560",
            "only system UI is on the screen",
            Some(true),
        );
        assert!(r.contains("lock screen is showing"), "{r}");
        assert!(
            r.contains("smix sim boot --device emulator-6560 --unlock-pin <pin>"),
            "{r}"
        );
        assert!(!r.contains("--force"), "{r}");
    }

    #[test]
    fn a_screen_not_known_to_be_locked_keeps_the_stuck_runner_advice() {
        for keyguard in [Some(false), None] {
            let r = unsettled_refusal(
                22095,
                "emulator-6560",
                "only system UI is on the screen",
                keyguard,
            );
            assert!(r.contains("--platform android --force"), "{r}");
            assert!(!r.contains("--unlock-pin"), "{r}");
        }
    }

    const WHY: &str = "no readable application window is attached — only nothing at all";

    fn state(w: Option<Wakefulness>, k: Option<bool>) -> ScreenState {
        ScreenState {
            wakefulness: w,
            keyguard_showing: k,
            system_ui_running: Some(true),
            not_responding: None,
            focus: None,
            in_front: None,
        }
    }

    /// A consumer's screen: a password manager's "save password?" prompt
    /// in front of their app, and the refusal blamed the instrumentation.
    #[test]
    fn a_window_of_another_package_in_front_is_named_and_the_runner_is_not_blamed() {
        let mut s = state(Some(Wakefulness::Awake), Some(false));
        s.focus = Some(
            "com.google.android.gms/com.google.android.gms.autofill.ui.AutofillSaveActivity".into(),
        );
        let text = no_app_refusal(1, "emulator-6554", WHY, s.clone());
        assert!(
            text.contains("A window of com.google.android.gms holds the focus"),
            "{text}"
        );
        assert!(!text.contains("crashed-and-restarted"), "{text}");
        // the runner's own answer, when it has one, is the one named
        s.in_front = Some("android".into());
        let text = no_app_refusal(1, "emulator-6554", WHY, s);
        assert!(
            text.contains("A window of android holds the focus"),
            "{text}"
        );
        assert!(
            text.contains("AutofillSaveActivity"),
            "the platform's title is evidence: {text}"
        );
    }

    #[test]
    fn an_overlays_window_type_is_not_read_as_its_package() {
        let mut s = state(Some(Wakefulness::Awake), Some(false));
        // measured on emulator-5554, API 36, with the fixture's overlay up
        s.focus = Some("Sys2038:dev.smix.fixture/dev.smix.fixture.OverlayActivity".into());
        let text = no_app_refusal(1, "emulator-6554", WHY, s);
        assert!(
            text.contains("A window of dev.smix.fixture holds the focus"),
            "{text}"
        );
    }

    #[test]
    fn system_ui_holding_the_focus_is_not_called_something_in_front() {
        let mut s = state(Some(Wakefulness::Awake), Some(false));
        for title in [
            "NotificationShade",
            "com.android.systemui/com.android.systemui.Foo",
        ] {
            s.focus = Some(title.into());
            let text = no_app_refusal(1, "emulator-6554", WHY, s.clone());
            assert!(text.contains("crashed-and-restarted"), "{title}: {text}");
        }
    }

    #[test]
    fn the_focused_window_is_read_from_a_real_dump() {
        // measured on emulator-5554, API 36, with a permission dialog up
        let dump = "  mCurrentFocus=Window{cdcd6de u0 com.google.android.permissioncontroller/com.android.permissioncontroller.permission.ui.GrantPermissionsActivity}\n  mFocusedApp=ActivityRecord{130209139 u0 x/y t1996}\n";
        assert_eq!(
            parse_current_focus(dump).as_deref(),
            Some(
                "com.google.android.permissioncontroller/com.android.permissioncontroller.permission.ui.GrantPermissionsActivity"
            )
        );
        assert_eq!(parse_current_focus("  mCurrentFocus=null\n"), None);
        assert_eq!(parse_current_focus("nothing\n"), None);
    }

    #[test]
    fn a_system_ui_that_is_not_running_is_named_before_the_lock_screen() {
        let mut s = state(Some(Wakefulness::Awake), Some(true));
        s.system_ui_running = Some(false);
        let text = no_app_refusal(1, "emulator-6554", WHY, s);
        assert!(text.contains("system UI is not running"), "{text}");
        assert!(!text.contains("crashed-and-restarted"), "{text}");
        assert!(!text.contains("lock screen is showing"), "{text}");
    }

    #[test]
    fn a_not_responding_dialog_is_named_with_its_app() {
        let mut s = state(Some(Wakefulness::Awake), Some(false));
        s.not_responding = Some("com.android.systemui".into());
        let text = no_app_refusal(1, "emulator-6554", WHY, s);
        assert!(text.contains("isn't responding"), "{text}");
        assert!(text.contains("com.android.systemui"), "{text}");
        assert!(!text.contains("crashed-and-restarted"), "{text}");
    }

    #[test]
    fn the_not_responding_window_is_read_from_a_real_dump() {
        let dump =
            "  Window #3 Window{f7edd3 u0 Application Not Responding: com.android.systemui}:\n";
        assert_eq!(
            parse_not_responding(dump).as_deref(),
            Some("com.android.systemui")
        );
        assert_eq!(
            parse_not_responding("  Window #1 Window{16dbb46 u0 com.android.launcher3}:\n"),
            None
        );
    }

    #[test]
    fn a_display_that_is_off_is_named_and_the_runner_is_not_blamed() {
        for w in [Wakefulness::Asleep, Wakefulness::Dozing] {
            let text = no_app_refusal(1, "emulator-6554", WHY, state(Some(w), Some(true)));
            assert!(text.contains("display is off"), "{text}");
            assert!(
                text.contains("smix sim wake --device emulator-6554"),
                "{text}"
            );
            assert!(!text.contains("crashed-and-restarted"), "{text}");
        }
    }

    #[test]
    fn a_lock_screen_is_named_and_the_runner_is_not_blamed() {
        let text = no_app_refusal(
            1,
            "emulator-6554",
            WHY,
            state(Some(Wakefulness::Awake), Some(true)),
        );
        assert!(text.contains("lock screen is showing"), "{text}");
        assert!(!text.contains("crashed-and-restarted"), "{text}");
    }

    #[test]
    fn an_awake_unlocked_device_with_no_app_is_the_instrumentation() {
        let text = no_app_refusal(
            1,
            "emulator-6554",
            WHY,
            state(Some(Wakefulness::Awake), Some(false)),
        );
        assert!(text.contains("crashed-and-restarted"), "{text}");
        // the bring-up that says this stops the runner it refused, so the
        // remedy named is the next bring-up, never a `runner down`
        assert!(text.contains("smix runner up --platform android --device emulator-6554"));
        assert!(!text.contains("runner down"), "{text}");
    }

    #[test]
    fn a_screen_that_could_not_be_read_says_so() {
        let text = no_app_refusal(1, "emulator-6554", WHY, state(None, None));
        assert!(text.contains("could not read"), "{text}");
    }

    #[test]
    fn the_keyguard_line_is_read_from_a_real_dump() {
        let dump = "    mKeyguardDrawComplete=true mWindowManagerDrawComplete=true\n    isKeyguardShowing=true\n";
        assert_eq!(parse_keyguard_showing(dump), Some(true));
        assert_eq!(
            parse_keyguard_showing("    isKeyguardShowing=false\n"),
            Some(false)
        );
        assert_eq!(parse_keyguard_showing("nothing here\n"), None);
    }
}

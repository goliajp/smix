//! The failed Android bring-ups whose sentence is reached only after a
//! settle has waited out its whole limit, read in this process: the screen
//! is a stand-in that answers as the device would, and the clock moves only
//! when the wait sleeps on it, so each row says how long the wait took on
//! it without this test sitting that time out. Each row is the sentence the
//! bring-up fails with before what it took back is said after it.

use std::time::{Duration, Instant};

use super::super::unfinished::started_settled;
use super::super::up::answering_settled;
use super::super::{AndroidUpError, sees_an_app};
use super::still::{Paused, Still};
use crate::android_bring_back::{Clock, settle_on};
use crate::android_foreground::{Screen, Window, parse_windows};
use crate::android_screen_state::ScreenState;

const SERIAL: &str = "emulator-5998";
const PORT: u16 = 22093;
const APP: &str = "com.example.app";

/// The windows a runner answers `/windows` with, as it puts them.
fn windows(listed: &str) -> Vec<Window> {
    parse_windows(&format!(r#"{{"ok":true,"windows":{listed}}}"#)).expect("a window list")
}

const SYSTEM_UI_ONLY: &str =
    r#"[{"package":"com.android.systemui","type":2,"rootReadable":true,"focused":true}]"#;
const A_DIALOG: &str =
    r#"[{"package":"com.example.dialog","type":2,"rootReadable":true,"focused":true}]"#;
const ANOTHER_APP: &str =
    r#"[{"package":"com.example.other","type":1,"rootReadable":true,"focused":true}]"#;
const THE_APP: &str =
    r#"[{"package":"com.example.app","type":1,"rootReadable":true,"focused":true}]"#;

/// A device whose runner lists `listed` windows with `resumed` resumed, and
/// whose `dumpsys power` and `dumpsys window` answer `power` and `window`.
fn still(listed: &str, resumed: &str, power: &str, window: &str) -> Still {
    Still(
        Screen {
            resumed: Some(resumed.into()),
            windows: windows(listed),
        },
        ScreenState {
            wakefulness: smix_adb::parse_wakefulness(power),
            keyguard_showing: smix_adb::screen_state::parse_keyguard_showing(window),
            system_ui_running: Some(true),
            not_responding: smix_adb::screen_state::parse_not_responding(""),
            focus: smix_adb::screen_state::parse_current_focus(window),
            in_front: None,
        },
    )
}

/// A runner already answering on a screen of `listed` windows with
/// `resumed` resumed, asked to leave `app` in front; `keyguard` is the
/// line `dumpsys window` answers.
fn answering(
    clock: &Paused,
    listed: &str,
    resumed: &str,
    app: Option<&str>,
    keyguard: &str,
) -> AndroidUpError {
    let mut device = still(listed, resumed, AWAKE, keyguard);
    let settled = settle_on(&mut device, clock, app, false);
    answering_settled(settled, SERIAL, PORT, false, &mut device)
        .expect_err("the bring-up is refused")
}

/// The runner this bring-up started, on a screen of `listed` windows with
/// `resumed` resumed; `power` and `window` are the lines `dumpsys power`
/// and `dumpsys window` answer.
fn started(
    clock: &Paused,
    listed: &str,
    resumed: &str,
    app: Option<&str>,
    power: &str,
    window: &str,
) -> AndroidUpError {
    let mut device = still(listed, resumed, power, window);
    let settled = settle_on(&mut device, clock, app, app.is_some());
    started_settled(
        settled,
        || sees_an_app(&windows(listed)),
        &mut device,
        SERIAL,
        PORT,
    )
    .expect_err("the bring-up is refused")
}

const AWAKE: &str = "  mWakefulness=Awake";
const UNLOCKED: &str = "  isKeyguardShowing=false";
const LOCKED: &str = "  isKeyguardShowing=true";

fn unlock() -> String {
    format!(
        "smix sim boot --device {SERIAL} --unlock-pin <pin>\nenters its PIN (or \
         SMIX_UNLOCK_PIN) and dismisses a lock screen without one; it answers once the lock \
         screen is gone."
    )
}

const ONLY_SYSTEM_UI: &str = "only system UI is on the screen, and it is still there after \
     putting the notification shade away (windows: com.android.systemui (an input method \
     window, focused)). Either a lock screen is up or the instrumentation crashed and was \
     restarted and sees nothing else";

fn no_app(screen: &str) -> String {
    format!(
        "the runner answers /health on {PORT} but its automation is not usable: no readable \
         application window is attached — the windows are com.android.systemui (an input \
         method window, focused). Every tree it serves would carry those and nothing \
         else\n{screen}"
    )
}

fn a_dialog_covers_the_app(clock: &Paused) -> (AndroidUpError, String) {
    let said = answering(clock, A_DIALOG, APP, None, UNLOCKED);
    let says = format!(
        "port {PORT} answers /health, but a window of com.example.dialog holds the focus and \
         no application window can be read behind it (windows: com.example.dialog (an input \
         method window, focused)) — a system dialog or an input method's own screen is in \
         front of the app. smix does not dismiss it: a BACK key would answer it for whoever \
         uses the device. Close it on the device and bring the runner up again."
    );
    (said, says)
}

fn the_lock_screen_over_a_runner_answering(clock: &Paused) -> (AndroidUpError, String) {
    let said = answering(clock, SYSTEM_UI_ONLY, APP, None, LOCKED);
    let says = format!(
        "port {PORT} answers /health, but the lock screen is showing: the app is behind it, \
         where the automation cannot read it. The runner is fine. Unlock the device and bring \
         the runner up again:\n  {}\n(what was read: {ONLY_SYSTEM_UI})",
        unlock()
    );
    (said, says)
}

fn only_system_ui_on_a_runner_answering(clock: &Paused) -> (AndroidUpError, String) {
    let said = answering(clock, SYSTEM_UI_ONLY, APP, None, UNLOCKED);
    let says = format!(
        "port {PORT} answers /health, but {ONLY_SYSTEM_UI}.\n\nIf no lock screen is up, the \
         runner itself is stuck; bring it back in place:\n  smix runner up --device {SERIAL} \
         --platform android --force"
    );
    (said, says)
}

fn the_app_never_comes_in_front(clock: &Paused) -> (AndroidUpError, String) {
    let said = answering(clock, ANOTHER_APP, "com.example.other", Some(APP), UNLOCKED);
    let says = "com.example.app was started and is not the resumed activity 20s later — \
                com.example.other is";
    (said, says.into())
}

fn on_and_unlocked_and_no_app(clock: &Paused) -> (AndroidUpError, String) {
    let said = started(clock, SYSTEM_UI_ONLY, APP, None, AWAKE, UNLOCKED);
    let says = no_app(&format!(
        "The display is on and unlocked, so this is what a crashed-and-restarted \
         instrumentation looks like — the server is up, `getWindows()` is not. Bring the \
         runner up again:\n  smix runner up --platform android --device {SERIAL}"
    ));
    (said, says)
}

fn locked_and_no_app(clock: &Paused) -> (AndroidUpError, String) {
    let said = started(clock, SYSTEM_UI_ONLY, APP, None, AWAKE, LOCKED);
    let says = no_app(&format!(
        "The lock screen is showing: the app is behind it, where the automation cannot read \
         it. The runner was not at fault. Unlock the device and bring the runner up again:\n  \
         {}",
        unlock()
    ));
    (said, says)
}

fn off_and_no_app(clock: &Paused) -> (AndroidUpError, String) {
    let said = started(
        clock,
        SYSTEM_UI_ONLY,
        APP,
        None,
        "  mWakefulness=Asleep",
        UNLOCKED,
    );
    let says = no_app(&format!(
        "The display is off (Asleep): nothing is drawn, so there is no application window to \
         read. The runner was not at fault. Wake the device and bring the runner up again:\n  \
         smix sim wake --device {SERIAL}\nsmix does not turn a device's screen on by itself."
    ));
    (said, says)
}

fn the_stopped_app_s_window_stays(clock: &Paused) -> (AndroidUpError, String) {
    let said = started(clock, THE_APP, APP, Some(APP), AWAKE, UNLOCKED);
    let says = "com.example.app was stopped and its window was still listed 20s later";
    (said, says.into())
}

/// A place of a failed bring-up read in this process, and how long the
/// settle before it waits on the clock.
struct Row {
    /// The function the sentence is built in, as the list of every place
    /// names it.
    origin: &'static str,
    took: Duration,
    drive: fn(&Paused) -> (AndroidUpError, String),
}

const SETTLE: Duration = Duration::from_secs(20);

const ROWS: [Row; 8] = [
    Row {
        origin: "smix-capsule runner_android/up.rs:judge_running_runner (covered)",
        took: Duration::from_secs(3),
        drive: a_dialog_covers_the_app,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:unsettled_refusal (locked)",
        took: SETTLE,
        drive: the_lock_screen_over_a_runner_answering,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:unsettled_refusal (read unlocked)",
        took: SETTLE,
        drive: only_system_ui_on_a_runner_answering,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:await_in_front",
        took: SETTLE,
        drive: the_app_never_comes_in_front,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (awake and unlocked)",
        took: SETTLE,
        drive: on_and_unlocked_and_no_app,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (locked)",
        took: SETTLE,
        drive: locked_and_no_app,
    },
    Row {
        origin: "smix-capsule android_screen_state.rs:no_app_refusal (display off)",
        took: SETTLE,
        drive: off_and_no_app,
    },
    Row {
        origin: "smix-capsule android_bring_back.rs:start_app (window still listed)",
        took: SETTLE,
        drive: the_stopped_app_s_window_stays,
    },
];

#[test]
fn a_failed_android_runner_up_after_a_whole_settle_says_its_sentence_on_a_paused_clock() {
    // every wrong row is named at once, not only the first
    let mut wrong = Vec::new();
    let mut read = 0;
    for row in &ROWS {
        let began = Instant::now();
        let clock = Paused::at(began);
        let (said, says) = (row.drive)(&clock);
        let said = said.to_string();
        if said != says {
            wrong.push(format!(
                "{} said\n  {said:?}\nand not\n  {says:?}",
                row.origin
            ));
        }
        let took = clock.now() - began;
        if took != row.took {
            wrong.push(format!(
                "{} waited {took:?}, not {:?}",
                row.origin, row.took
            ));
        }
        read += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    assert_eq!(read, 8);
}

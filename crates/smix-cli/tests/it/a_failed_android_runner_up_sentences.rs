//! The whole sentence a failed Android `runner up` prints, built from the
//! values of the run that drove it (its temporary directory, its port).
//! Sentences of the same shape are built by one helper here, so a word
//! changed in the producing code turns every row of that shape red.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::Output;

use super::a_device_change_is_read_back::Host;

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::{EMULATOR, executable};

/// Drive every row: exit 1, one JSON object that is not ok, the row's
/// cause, and in `why` the whole sentence the row expects, the same as on
/// stderr. Every row is driven before a wrong sentence or cause fails the
/// test, so all rows of one shape show at once. The count of rows driven.
pub(super) fn driven(rows: &[Row]) -> usize {
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in rows {
        let Said { out, says } = (row.drive)();
        let what = row.origin;
        assert_eq!(out.status.code(), Some(1), "{what}: {}", text(&out));
        let said = object(&out, what);
        assert_eq!(said["ok"], false, "{what}: {said}");
        assert_eq!(said["verb"], "runner up", "{what}: {said}");
        let why = said["why"].as_str().expect("a sentence");
        if why != says {
            wrong.push(format!("{what} said\n  {why:?}\nand not\n  {says:?}"));
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("error: {why}")),
            "{what}: the reason is not the sentence on stderr: {stderr}"
        );
        if said["cause"] != row.cause {
            wrong.push(format!(
                "{what} ({}) is the {}'s and printed {}",
                row.fails, row.cause, said["cause"]
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    driven
}

/// A place of a failed bring-up, whose failure it is, and how it is driven.
pub(super) struct Row {
    /// The function the sentence is built in.
    pub(super) origin: &'static str,
    pub(super) fails: &'static str,
    pub(super) cause: &'static str,
    pub(super) drive: fn() -> Said,
}

/// What the binary printed, and the whole sentence it must have said.
pub(super) struct Said {
    pub(super) out: Output,
    pub(super) says: String,
}

/// What a bring-up that started something says after its failure when it
/// took everything back.
pub(super) fn taken_back(port: &str) -> String {
    format!(
        "\nThe runner this bring-up started was stopped and the forward of host port {port} \
         removed: nothing of it is running on {EMULATOR}. The runner's package stays installed \
         there."
    )
}

/// adb lists no ready device by the emulator's serial.
pub(super) fn not_listed() -> String {
    format!(
        "adb has no ready device \"{EMULATOR}\". Start the emulator with `smix sim boot \
         --device <alias>`, or pass the serial of a running one."
    )
}

/// The app named with `--app` is not installed.
pub(super) fn not_installed() -> String {
    format!(
        "com.example.app is not installed on {EMULATOR}. Install it first: smix sim install \
         --device {EMULATOR} <path-to.apk>"
    )
}

/// The cause a log line names for an instrumentation that ended or never
/// answered, in the words the sentence carries after it.
pub(super) const ANOTHER_CLIENT: &str = " Another UiAutomation client holds the device's \
     accessibility connection — `uiautomator events`, another instrumentation, or another \
     tool's runner — and Android allows one at a time. Stop it and bring the runner up again.";
pub(super) const NOT_ATTACHED: &str = " Android gave up starting the runner's process: it did \
     not attach within the time the system allows a starting process, which a heavily loaded \
     machine or device can exceed. Nothing is wrong with the runner; bring it up again once the \
     load has come down.";

/// The words a sentence carries after it when the instrumentation's log
/// could not be read; `words` are the system's.
pub(super) fn log_unread(words: &str) -> String {
    format!(" The instrumentation's log could not be read: {words}.")
}

/// The instrumentation ended with exit status 1 before the runner on `port`
/// answered; `because` is one of the causes above or empty, `tail` its log.
pub(super) fn ended(port: &str, because: &str, tail: &str) -> String {
    format!(
        "the runner's instrumentation ended (exit status: 1) before it answered /health on \
         {port}.{because}\nLog tail:\n{tail}{}",
        taken_back(port)
    )
}

/// The runner on `port` did not answer within one second.
pub(super) fn not_healthy(port: &str, because: &str, tail: &str) -> String {
    format!(
        "runner did not become healthy within 1s.{because}\nLog tail:\n{tail}{}",
        taken_back(port)
    )
}

/// How a lock screen is put away, as both refusals over one say it.
pub(super) fn unlock() -> String {
    format!(
        "smix sim boot --device {EMULATOR} --unlock-pin <pin>\nenters its PIN (or \
         SMIX_UNLOCK_PIN) and dismisses a lock screen without one; it answers once the lock \
         screen is gone."
    )
}

/// The windows a runner that sees only system UI serves.
pub(super) const SYSTEM_UI: &str = "com.android.systemui (an input method window, focused)";

/// The runner this bring-up started on `port` serves no application
/// window; `screen` is what the device said of its screen.
pub(super) fn no_app(port: &str, screen: &str) -> String {
    format!(
        "the runner answers /health on {port} but its automation is not usable: no readable \
         application window is attached — the windows are {SYSTEM_UI}. Every tree it serves \
         would carry those and nothing else\n{screen}{}",
        taken_back(port)
    )
}

/// The windows a runner answering serves when they are system UI only.
pub(super) fn only_system_ui() -> String {
    format!(
        "only system UI is on the screen, and it is still there after putting the notification \
         shade away (windows: {SYSTEM_UI}). Either a lock screen is up or the instrumentation \
         crashed and was restarted and sees nothing else"
    )
}

/// The runner's APK as the checkout's runner tree builds it.
pub(super) const APK: &str =
    "android-runner/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk";

/// An APK in the checkout's runner tree no older than its sources.
pub(super) fn a_current_apk(host: &Host) -> PathBuf {
    let apk = host.dir.path().join(APK);
    std::fs::create_dir_all(apk.parent().expect("a directory")).expect("the APK's directory");
    std::fs::write(&apk, "an apk").expect("an APK");
    apk
}

/// An APK an hour older than the Kotlin beside it, so gradle is run, with
/// a `gradlew` that runs `script` when one is given.
pub(super) fn an_apk_older_than_its_sources(host: &Host, gradlew: Option<&str>) -> PathBuf {
    let apk = a_current_apk(host);
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&apk)
        .and_then(|f| f.set_modified(hour_ago))
        .expect("age the APK");
    let tree = host.dir.path().join("android-runner");
    let src = tree.join("app/src/androidTest");
    std::fs::create_dir_all(&src).expect("the sources' directory");
    std::fs::write(src.join("RunnerTest.kt"), "class RunnerTest").expect("a source");
    if let Some(script) = gradlew {
        executable(&tree.join("gradlew"), &format!("#!/bin/sh\n{script}\n"));
    }
    apk
}

/// What adb says when `am force-stop` of `package` exits 1 with `said` on
/// its stderr.
pub(super) fn not_stopped(package: &str, said: &str) -> String {
    format!("`adb -s {EMULATOR} shell am force-stop {package}` exited exit status: 1: {said}")
}

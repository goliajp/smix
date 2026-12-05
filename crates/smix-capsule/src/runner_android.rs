//! `smix runner up/down` for the Android emulator.
//!
//! The iOS path drives xcodebuild; this one drives adb. Same contract,
//! same state file, same "block until /health answers" promise — the
//! difference is only what gets spawned.
//!
//! Bringing the Kotlin runner up by hand takes three steps that were
//! documented nowhere: install the instrumentation APK, forward the
//! port, and `am instrument` the server entry point. Anyone who wanted
//! `smix run --platform android` had to reverse-engineer them from the
//! runner's source.
//!
//! **Every adb invocation here names its device with `-s`.** An adb
//! command without it targets whatever single device is attached — and
//! when a developer's own phone is plugged in alongside the emulator,
//! "whatever" is a coin flip. `gradlew install*` has no such guard at
//! all, which is why this installs via `adb -s` rather than a gradle
//! task.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::holder_gate::DownError;
use crate::runner::health_ok;

mod forwards;
pub use forwards::{ForwardReceipt, down_verdict, forward_receipt, settle_android_rows};
mod apk;
mod down;
mod instrumentation;
mod up;
pub(crate) use apk::*;
pub use down::*;
use instrumentation::*;
pub use up::*;

/// The Kotlin runner's HTTP port, by convention.
pub const DEFAULT_ANDROID_PORT: u16 = smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT;

/// Instrumentation coordinates of the runner's server entry point.
/// `am instrument` needs all three, and a typo in any of them produces
/// `OK (0 tests)` — a silent no-op that looks like success.
const TEST_PACKAGE: &str = "dev.smix.runner.test";
const TEST_RUNNER: &str = "androidx.test.runner.AndroidJUnitRunner";
const SERVER_ENTRY: &str = "dev.smix.runner.RunnerTest#runServerForever";

pub(crate) fn adb(serial: &str) -> Command {
    let mut c = Command::new(&smix_adb::adb_path().0);
    c.args(["-s", serial]);
    c
}

/// Application-window type, as `AccessibilityWindowInfo.TYPE_APPLICATION`
/// reports it. The launcher owns one on the home screen, so there is
/// always at least one on a working device.
const WINDOW_TYPE_APPLICATION: u64 = 1;

/// One GET against the forwarded runner port, response and all.
/// One GET against the forwarded runner port, headers and body.
///
/// Reads to `Content-Length` rather than to EOF. The runner announces
/// `Connection: close` and then leaves the socket open, so a reader that
/// waits for the close waits for its own timeout — five seconds, and
/// then an error, on every request against every real device. Both
/// predicates below are built on this, which is why the older of them
/// has been answering "cannot tell" since the day it was written:
/// verified against emulator-5554, where the full 166-byte response
/// arrived immediately and the socket stayed open until the deadline.
pub(crate) fn get_body(port: u16, path: &str) -> Result<String, ()> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2))
        .map_err(|_| ())?;
    // Longer than the runner's own SOCKET_READ_TIMEOUT, which is five
    // seconds: NanoHTTPD holds a connection open waiting for a second
    // request on it and only lets go when that elapses, so a request
    // issued right behind another one waits out that window before it is
    // answered. A five-second deadline here races the runner's five and
    // loses about as often as it wins — measured on emulator-5554, where
    // a /windows asked straight after a /health took exactly 5.0s to
    // answer, and this read gave up at 5.0s and reported "cannot tell".
    // Which is why the predicate built on it, and the older one beside
    // it, have been passing everything: they never got an answer to
    // judge. Ten seconds is past the runner's window, not a guess at how
    // slow a device might be.
    s.set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|_| ())?;
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .map_err(|_| ())?;

    let mut raw: Vec<u8> = Vec::new();
    let mut scratch = [0u8; 4096];
    loop {
        // A closed socket is still a legitimate ending — this reads to
        // whichever comes first, the declared length or the close.
        let n = match s.read(&mut scratch) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        raw.extend_from_slice(&scratch[..n]);
        let Some(head_end) = find_header_end(&raw) else {
            continue;
        };
        let Some(len) = content_length(&raw[..head_end]) else {
            // No length to wait for: the close is the only ending there
            // is, so keep reading until it comes.
            continue;
        };
        if raw.len() >= head_end + len {
            break;
        }
    }
    if raw.is_empty() {
        return Err(());
    }
    String::from_utf8(raw).map_err(|_| ())
}

/// Index just past the blank line that ends the headers.
fn find_header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

/// `Content-Length` off a header block, when it declares one.
fn content_length(head: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(head).ok()?;
    text.lines()
        .find_map(|l| {
            l.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        })
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
}

/// What `dumpsys activity activities` says is in front, if it says.
///
/// Read through `smix_adb::parse_resumed_activity`, the same reader
/// `smix sim frontmost` uses. This crate had its own, with the opposite
/// rule — it preferred `topResumedActivity=`, the other read
/// `ResumedActivity:` — and each had a test pinning its side against a
/// hand-written dump. On the device the display-level `ResumedActivity:`
/// line is the one that names the same activity as the window manager's
/// `mFocusedApp`; `topResumedActivity=` is printed once per task.
pub(crate) fn resumed_package(serial: &str) -> Option<String> {
    let out = adb(serial)
        .args(["shell", "dumpsys", "activity", "activities"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    smix_adb::parse_resumed_activity(&String::from_utf8_lossy(&out.stdout)).map(|(pkg, _)| pkg)
}

/// Is the runner's view of the device the device's current one?
///
/// `automation_sees_an_app` asks whether *an* application window is
/// attached and readable. That is a weaker question than it looks: an
/// instrumentation whose accessibility connection went stale keeps
/// serving the windows it saw before, and a leftover consumer app is a
/// readable type-1 window like any other — so the runner passes that
/// check while every tree it serves describes a screen nobody is
/// looking at. Reproduced on emulator-5554: `dev.smix.fixture` in
/// front, `/windows` listing systemui plus a consumer app installed
/// hours earlier, `/tree` carrying no package at all.
///
/// Telling those apart needs a second source that cannot be wrong in
/// the same direction, so this one comes from the device rather than
/// from the runner: whatever the platform says is resumed has to be
/// among the windows the runner can see.
///
/// An unknown answer is not a failing one. A runner too old for the
/// route, a transport hiccup, an unparseable body, or no foreground to
/// compare against all return Ok — this exists to catch a runner shown
/// to be behind, not to invent a verdict it could not reach.
pub fn runner_view_is_current(port: u16, foreground_package: &str) -> Result<(), String> {
    if foreground_package.is_empty() {
        return Ok(());
    }
    let Ok(body) = get_body(port, "/windows") else {
        return Ok(());
    };
    let Some(start) = body.find('{') else {
        return Ok(());
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&body[start..]) else {
        return Ok(());
    };
    let Some(windows) = doc.get("windows").and_then(|w| w.as_array()) else {
        return Ok(());
    };
    let seen: Vec<&str> = windows
        .iter()
        .filter_map(|w| w.get("package").and_then(serde_json::Value::as_str))
        .collect();
    if seen.contains(&foreground_package) {
        return Ok(());
    }
    // An empty list is not a missing answer. Reaching here means the
    // route was served and the runner named nothing — seen on
    // emulator-5554 with /health at 200 and `dumpsys accessibility`
    // reporting `Bound services:{}`: the HTTP face alive, the sensing
    // face dead. Reading that as "cannot tell" is how the blindest
    // runner of all would pass.
    if seen.is_empty() {
        return Err(format!(
            "the runner sees no windows at all while {foreground_package} is \
             resumed on the device. Its HTTP server answers and its \
             accessibility connection does not — every tree it serves would \
             be empty"
        ));
    }
    Err(format!(
        "the runner does not see the app that is in front. \
         {foreground_package} is resumed on the device; the runner's windows \
         are {}. Its accessibility connection is behind the device — every \
         tree it serves describes a screen nobody is looking at",
        seen.join(", ")
    ))
}

/// Does the runner's automation see any application window at all?
///
/// Read from `/windows`, which is the route that exists to tell "not
/// attached" from "attached but unreadable" apart. A runner too old to
/// serve it is not judged — an unknown answer is not a failing one.
fn automation_sees_an_app(port: u16) -> Result<(), NoApp> {
    // The crate's own socket read rather than an HTTP client crate:
    // `read_health_bytes` next door does exactly this, and a dependency
    // for one GET is a dependency for something already written.
    //
    // A runner too old to serve the route, or any transport hiccup,
    // answers nothing — and an unknown answer is not a failing one.
    let Ok(body) = get_body(port, "/windows") else {
        return Ok(());
    };
    let Some(windows) = crate::android_foreground::parse_windows(&body) else {
        return Ok(());
    };
    if windows
        .iter()
        .any(|w| w.kind == WINDOW_TYPE_APPLICATION && w.readable)
    {
        return Ok(());
    }
    Err(NoApp {
        why: format!(
            "no readable application window is attached — the windows are {}. \
             Every tree it serves would carry those and nothing else",
            crate::android_foreground::describe(&windows)
        ),
        in_front: windows
            .iter()
            .find(|w| w.focused)
            .map(|w| w.package.clone())
            .filter(|p| !p.is_empty() && p != "com.android.systemui"),
    })
}

/// Why the automation sees no application, and what holds the focus
/// instead when the runner could name it.
struct NoApp {
    why: String,
    in_front: Option<String>,
}

/// `adb forward` argv mapping a host port onto the runner's fixed
/// device port.
fn forward_argv(host_port: u16) -> Vec<String> {
    vec![
        "forward".into(),
        format!("tcp:{host_port}"),
        format!("tcp:{DEFAULT_ANDROID_PORT}"),
    ]
}

/// Is this serial actually attached and ready?
fn device_present(serial: &str) -> bool {
    let Ok(Ok(out)) = smix_adb::std_command().map(|mut adb| adb.args(["devices"]).output()) else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|l| l.starts_with(serial) && l.split_whitespace().nth(1) == Some("device"))
}

#[cfg(test)]
mod tests;

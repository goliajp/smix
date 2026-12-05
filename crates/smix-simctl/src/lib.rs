#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! smix-simctl — xcrun simctl child_process wrapper (outer crate).
//!
//! All operations shell out to `xcrun simctl <subcommand>`; JSON-formatted
//! outputs (list runtimes, list devices, screenshot binary) are parsed with
//! serde_json / raw bytes. Tokio's `process::Command` is the async spawn
//! primitive.
//!
//! This is an outer crate — allowed to depend on the wider tokio ecosystem.
//! Use it from cement (smix-cli / smix-mcp) or from a higher-level driver
//! wrapper.

#![doc(html_root_url = "https://docs.smix.dev/smix-simctl")]

mod app_data;
mod locale;
pub use app_data::sandbox_paths;
pub use locale::LocaleWritten;
mod defaults;
mod terminate;
use defaults::did_not_start;
pub use defaults::{
    DEFAULTS_PROGRAMS, defaults_key_is_absent, parse_defaults_bool, spawn_did_not_start,
};
pub mod accessibility;
/// Crash reports macOS wrote for a simulator's processes. See
/// [`crash_report::for_simulator`].
mod boot;
mod bplist;
mod capture;
mod child_env;
mod client_apps;
mod client_media;
pub mod crash_report;
pub mod devices;
/// Which of a simulator's screens is lit.
pub mod displays;
mod error;
/// Folding a foldable simulator.
pub mod keyboard;
#[cfg(target_os = "macos")]
mod keyboard_sys;
pub mod notifications;
mod png_srgb;
pub mod poster_store;
pub mod posture;
#[cfg(target_os = "macos")]
mod posture_sys;
pub mod registry;
/// Adaptive `xcrun simctl io screenshot` pacer. See
/// [`screenshot_pacer::ScreenshotPacer`].
pub mod screenshot_pacer;
pub mod settings;
/// Persistent CoreSimulator framebuffer capture via a resident
/// `smix-capture-host`. See [`surface_capture::SurfaceCaptureHost`].
pub mod surface_capture;
pub mod tcc;
mod telemetry;
pub use child_env::compose_child_env;
use child_env::*;
pub use client_media::*;
pub use error::*;
pub use png_srgb::*;
pub use telemetry::*;

use screenshot_pacer::{ScreenshotPacer, ScreenshotPacerConfig};
use serde::{Deserialize, Serialize};
use std::io;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::process::Command;
use tokio::time::sleep;

/// Handle to an active `xcrun simctl io recordVideo` child process. Pair
/// with [`SimctlClient::record_video_stop`] for SIGINT-and-wait shutdown
/// (so the mp4 trailer is flushed). Dropping the handle without `stop`
/// would tokio-SIGKILL on Drop and truncate the output file.
#[derive(Debug)]
pub struct RecordingHandle {
    pub(crate) child: tokio::process::Child,
    /// Output mp4 path verbatim as passed to `record_video_start`.
    pub path: String,
    /// Wall-clock start time for "recording in progress for Xs" diagnostics.
    pub started_at: std::time::Instant,
}

impl RecordingHandle {
    /// Pid of the `simctl io … recordVideo` child.
    ///
    /// Needed by anything that must record this process somewhere it will
    /// outlive us: a recording whose only handle is this struct dies with
    /// the process holding it, and the mp4 it was writing loses its
    /// trailer with no one left who knows to send the SIGINT that would
    /// have saved it.
    ///
    /// `None` once the child has been reaped.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }
}

// -------------------- types ----------------------------------------------

/// One iOS / watchOS / tvOS runtime installed on the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimctlRuntime {
    /// Fully-qualified runtime identifier (e.g. `"com.apple.CoreSimulator.SimRuntime.iOS-17-0"`).
    pub identifier: String,
    /// Human-readable name (e.g. `"iOS 17.0"`).
    pub name: String,
    /// Version string (e.g. `"17.0"`).
    pub version: String,
    /// Whether the runtime is available for booting devices.
    pub is_available: bool,
}

/// One simulator device known to `xcrun simctl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimctlDevice {
    /// Device UDID (stable identifier).
    pub udid: String,
    /// Human-readable name.
    pub name: String,
    /// Current state (`"Booted"` / `"Shutdown"` / `"Creating"` / etc.).
    pub state: String,
    /// Whether the device is available for booting.
    pub is_available: bool,
    /// Device-type identifier (e.g. `"com.apple.CoreSimulator.SimDeviceType.iPhone-15"`).
    #[serde(rename = "deviceTypeIdentifier", default)]
    pub device_type_identifier: String,
    /// Runtime identifier this device was created against.
    #[serde(rename = "runtimeIdentifier", default)]
    pub runtime_identifier: String,
}

/// Permission names accepted by `xcrun simctl privacy <udid> grant <name>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimctlPermission {
    /// Camera access.
    Camera,
    /// Photos library access.
    Photos,
    /// Location access (while-in-use).
    Location,
    /// Background location access (always).
    LocationAlways,
    /// Notification posting permission.
    Notifications,
    /// Microphone access.
    Microphone,
    /// Contacts access.
    Contacts,
    /// Calendar events access.
    Calendar,
    /// Reminders access.
    Reminders,
    /// Media library (music / video) access.
    Media,
    /// Motion / fitness sensor access.
    Motion,
    /// HomeKit accessory access.
    HomeKit,
    /// HealthKit data access.
    Health,
    /// Bluetooth device discovery / connection.
    Bluetooth,
    /// FaceID / TouchID biometric prompt.
    Faceid,
    /// Address-book (deprecated alias for `Contacts`).
    AddressBook,
}

impl SimctlPermission {
    /// Wire string used by `xcrun simctl privacy <udid> grant <name>`.
    pub fn as_str(self) -> &'static str {
        match self {
            SimctlPermission::Camera => "camera",
            SimctlPermission::Photos => "photos",
            SimctlPermission::Location => "location",
            SimctlPermission::LocationAlways => "location-always",
            SimctlPermission::Notifications => "notifications",
            SimctlPermission::Microphone => "microphone",
            SimctlPermission::Contacts => "contacts",
            SimctlPermission::Calendar => "calendar",
            SimctlPermission::Reminders => "reminders",
            SimctlPermission::Media => "media-library",
            SimctlPermission::Motion => "motion",
            SimctlPermission::HomeKit => "homekit",
            SimctlPermission::Health => "health",
            SimctlPermission::Bluetooth => "bluetooth",
            SimctlPermission::Faceid => "faceid",
            SimctlPermission::AddressBook => "addressbook",
        }
    }
}

/// UI appearance mode for `xcrun simctl ui <udid> appearance`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    /// Light mode.
    Light,
    /// Dark mode.
    Dark,
}

impl Appearance {
    /// Wire string used by `xcrun simctl ui <udid> appearance <mode>`.
    pub fn as_str(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }
}

/// Launched-app result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchResult {
    /// Process ID of the launched app.
    pub pid: u32,
}

// -------------------- subprocess ring buffer ----------------------------

/// Recorded snapshot of one `xcrun simctl` invocation.
/// Exposed so callers can dump the ring buffer for post-mortem when
/// something upstream fails.
#[derive(Clone, Debug)]
pub struct SubprocessRecord {
    /// argv as passed to `xcrun simctl` (excludes the `xcrun simctl`
    /// prefix; first entry is the subcommand).
    pub argv: Vec<String>,
    /// Exit code; `None` when the process failed to spawn or the
    /// output-capture path failed before recording the exit.
    pub exit_code: Option<i32>,
    /// Wall-clock milliseconds.
    pub wall_ms: u64,
    /// First 256 bytes of stderr (truncated).
    pub stderr_head: String,
    /// Wall-clock timestamp the invocation completed.
    pub timestamp: std::time::SystemTime,
}

/// The three diagnostic records smix keeps between runs.
///
/// All three were the same shape and the same two bugs: a write of
/// `let _ = write_json_atomic(...)`, which could not tell a full disk
/// from a success, and a read of `let Ok(x) = .. else { return }`,
/// which read a damaged file as an empty one and then overwrote it.
///
/// The swallowing had half a reason — persisting a diagnostic must not
/// break the `xcrun simctl` call the user actually asked for. That
/// reason survives here: failures are reported, never propagated. What
/// does not survive is the silence.
mod diag_store;

mod subprocess_ring;

// CLI-side resetAppData counter tracking.
//
// The `resetAppData` verb dispatches host-side (simctl openurl + metro
// log tail, no runner HTTP endpoint) so counters can't come from the
// runner's `/diagnostic/dump` payload. This module owns them,
// persisting to `~/.local/share/smix/reset-app-data-counters.json`
// so counter deltas across `smix run` invocations + `smix diagnostic
// dump` (later, separate process) all see the same data.
//
// Public API mirrors [`subprocess_ring`] shape for consistency.
mod reset_app_data_counters;

// Flow-attempt persistence for retry attribution. Called by `smix run`
// after each flow completes (all its attempts done); read by
// `smix diagnostic dump` to render the attribution table.
// One record per flow, under `attempt:<flowName>`, written while this
// process holds the store's own lock.
//
// It was a single machine-global blob rewritten whole, on a write that
// skipped itself when another smix held the lock. `smix run` records
// once and exits, so "the next attempt will persist" was never true:
// a busy neighbour meant the record simply did not exist — and the gate
// that reads these back cannot tell that from a flow that never ran.
mod flow_attempts;

// -------------------- client --------------------------------------------

/// Stateless wrapper around xcrun simctl. Methods are free functions
/// in spirit (no instance state beyond optionally-cached `xcrun` path);
/// kept as a struct for API ergonomics + future caching.
///
/// The client also holds a [`ScreenshotPacer`] that
/// throttles `xcrun simctl io screenshot` under high-frequency
/// load. Defaults are conservative (100 ms interval floor);
/// consumers whose flows are already loose are unaffected.
#[derive(Debug)]
pub struct SimctlClient {
    /// Screenshot pacer — enforces the interval floor, slow-path lift,
    /// and circuit breaker. Shared via `Arc<Mutex<_>>`
    /// so a cloned client (which callers occasionally do) still shares
    /// pressure accounting.
    screenshot_pacer: Arc<std::sync::Mutex<ScreenshotPacer>>,
    /// Resident per-UDID `smix-capture-host` processes for the direct
    /// IOSurface capture path. Shared so a cloned client reuses the same
    /// warm surfaces. See [`surface_capture`].
    capture_hosts: Arc<tokio::sync::Mutex<surface_capture::CaptureHostRegistry>>,
    /// UDIDs found to have a single screen. See [`capture`].
    one_screen: Arc<tokio::sync::Mutex<std::collections::HashSet<String>>>,
}

impl Default for SimctlClient {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a simulator in `state` can be recorded; `None` when simctl
/// does not list the UDID at all.
///
/// Asked before `recordVideo` is spawned because its own output cannot
/// answer this: on a shut-down simulator it prints "Recording started"
/// and "Wrote video to: …" and leaves a zero-byte file (measured
/// 2026-09-25). Only `Booted` has a screen; `Booting` and `Shutting Down`
/// are refused too rather than waited on — the caller booted or shut the
/// device and is the one who knows when it has finished.
///
/// # Errors
///
/// `NonZeroExit` naming the device and the state simctl reported.
pub fn recording_may_start(udid: &str, state: Option<&str>) -> Result<(), DeviceControlError> {
    match state {
        Some("Booted") => Ok(()),
        Some(other) => Err(DeviceControlError::non_zero_exit(
            "io recordVideo",
            -1,
            format!(
                "{udid} is {other}, not Booted: a simulator that is not on has no screen, and \
                 simctl would report \"Recording started\" and write an empty file. \
                 Boot it (`smix sim boot {udid}`) and start the recording again."
            ),
        )),
        None => Err(DeviceControlError::non_zero_exit(
            "io recordVideo",
            -1,
            format!(
                "simctl does not list {udid}, so there is no simulator screen to record. \
                 `smix sim list` shows the simulators this machine has."
            ),
        )),
    }
}

#[cfg(test)]
mod tests;

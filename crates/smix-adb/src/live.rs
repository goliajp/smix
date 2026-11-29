//! Which devices adb has, and which AVD each emulator is.

use crate::{AdbClient, adb_path, parse_devices_stdout};

impl AdbClient {
    /// Every running emulator paired with the AVD it is running.
    ///
    /// Synchronous because the callers are resolution paths, which run
    /// before anything has a device to await on; `adb devices` plus one
    /// console question per emulator measured 17 ms each on this machine.
    ///
    /// An emulator that does not answer with a name is **left out**
    /// rather than entered under an empty one. "It did not say" and "it
    /// is called nothing" are different facts, and the second one would
    /// match a row whose identity is missing — turning two unknowns into
    /// a confident wrong answer.
    pub fn live_emulators(&self) -> Vec<(String, String)> {
        self.live_devices()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(serial, avd)| Some((serial, avd?)))
            .collect()
    }

    /// Every device adb lists as `device`, each emulator paired with the
    /// AVD it answers as when it will say. `None` when adb could not be
    /// asked at all.
    ///
    /// The `None` is the point. [`Self::live_emulators`] answers an empty
    /// list both when nothing is running and when there is no adb to ask,
    /// which is harmless for resolving a name and wrong for judging that
    /// a device has left: a machine without adb on its PATH would record
    /// every emulator it ever had as gone.
    pub fn live_devices(&self) -> Option<Vec<(String, Option<String>)>> {
        let bin = self
            .binary
            .as_deref()
            .map_or_else(|| adb_path().0.clone(), std::path::PathBuf::from);
        if self.usable().is_err() {
            return None;
        }
        let _span = smix_timing::span("adb live devices (devices + emu avd name each)");
        // asked of the server's socket; with no server up, the client
        // starts one
        let listed = match crate::server::host_query("host:devices") {
            Ok(text) => text,
            Err(_) => {
                let out = std::process::Command::new(&bin)
                    .arg("devices")
                    .output()
                    .ok()?;
                if !out.status.success() {
                    return None;
                }
                String::from_utf8_lossy(&out.stdout).into_owned()
            }
        };
        let devices = parse_devices_stdout(&listed).ok()?;
        Some(
            devices
                .into_iter()
                .filter(|d| d.state == "device")
                .map(|d| {
                    let avd = d
                        .serial
                        .strip_prefix("emulator-")
                        .and_then(|port| avd_name_of(&bin, &d.serial, port));
                    (d.serial, avd)
                })
                .collect(),
        )
    }
}

/// The AVD the emulator `serial` runs, from its console on `port`; through
/// `adb emu` when the console will not answer this process (a token it
/// cannot read, a console that is not where the serial says).
fn avd_name_of(bin: &std::path::Path, serial: &str, port: &str) -> Option<String> {
    if let Some(name) = port
        .parse()
        .ok()
        .and_then(|p| crate::server::console_avd_name(p).ok())
    {
        return Some(name);
    }
    std::process::Command::new(bin)
        .args(["-s", serial, "emu", "avd", "name"])
        .output()
        .ok()
        .map(|out| crate::parse_avd_name(&String::from_utf8_lossy(&out.stdout)))
        .filter(|name| !name.is_empty())
}

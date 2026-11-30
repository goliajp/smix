//! An emulator's conditions a test may vary beyond the user's preferences:
//! the network's speed and delay, airplane mode, the battery, battery
//! saver, and the developer options that end activities and background
//! processes early, and auto-rotate.
//!
//! The network and the battery are the emulator's virtual hardware, set
//! through its console, so an app sees a slow link or a draining battery
//! as it would on a phone; the rest are the system's own settings.

use crate::{AdbClient, AdbError};

/// `shell/SmixShell.java`, built by `scripts/dev/build-shell-dex.sh`.
const SHELL_DEX: &[u8] = include_bytes!("../shell/smix-shell.dex");

/// The emulator's named network speeds: name, download and upload in
/// bit/s, as its console reports them after `network speed <name>`. `full`
/// is no limit.
pub const NETWORK_SPEEDS: [(&str, u64, u64); 9] = [
    ("gsm", 14_400, 14_400),
    ("hscsd", 57_600, 14_400),
    ("gprs", 57_600, 28_800),
    ("edge", 473_600, 473_600),
    ("umts", 384_000, 384_000),
    ("hsdpa", 13_980_000, 5_760_000),
    ("lte", 173_000_000, 58_000_000),
    ("evdo", 280_000_000, 75_000_000),
    ("full", 0, 0),
];

/// The emulator's named network delays: name, least and most latency in
/// ms. `gprs` reads the same as `umts`; `none` is no delay.
pub const NETWORK_DELAYS: [(&str, u32, u32); 5] = [
    ("gsm", 150, 550),
    ("edge", 80, 400),
    ("umts", 35, 200),
    ("gprs", 35, 200),
    ("none", 0, 0),
];

/// The lines the settings shell adds for these conditions, read in the
/// same `adb shell` as the rest: `battery.ac`, `battery.level`,
/// `battery.status`, `saver`, `cached.config`, `cached.max`.
pub(crate) const READ_STATE: &str = "dumpsys battery | sed -n \
     -e 's/^ *AC powered: /battery.ac=/p' -e 's/^ *level: /battery.level=/p' \
     -e 's/^ *status: /battery.status=/p'; \
     dumpsys power | sed -n 's/.*Battery Saver is currently: /saver=/p'; \
     echo \"cached.config=$(device_config get activity_manager max_cached_processes)\"; \
     dumpsys activity settings | sed -n 's/^ *CUR_MAX_CACHED_PROCESSES=/cached.max=/p'";

/// The network as the emulator's console reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    pub download_bps: u64,
    pub upload_bps: u64,
    pub min_latency_ms: u32,
    pub max_latency_ms: u32,
}

/// `network status`'s answer, by its four labelled lines.
fn network_of(out: &str) -> Option<Network> {
    let field = |label: &str| {
        out.lines()
            .find_map(|l| l.trim().strip_prefix(label))
            .and_then(|rest| rest.trim_start_matches(':').split_whitespace().next())
            .and_then(|n| n.parse::<u64>().ok())
    };
    Some(Network {
        download_bps: field("download speed")?,
        upload_bps: field("upload speed")?,
        min_latency_ms: u32::try_from(field("minimum latency")?).ok()?,
        max_latency_ms: u32::try_from(field("maximum latency")?).ok()?,
    })
}

impl AdbClient {
    /// The emulator's network speed and delay.
    ///
    /// # Errors
    ///
    /// What stopped adb, or a console answer without the four values.
    pub async fn network(&self, serial: &str) -> Result<Network, AdbError> {
        let out = self.emu(serial, &["network", "status"]).await?;
        network_of(&out).ok_or_else(|| AdbError::Malformed {
            subcommand: "emu network status".into(),
            detail: out.trim().to_owned(),
        })
    }

    /// The network speed: one of [`NETWORK_SPEEDS`] by name, or download
    /// and upload in kbit/s.
    ///
    /// # Errors
    ///
    /// What stopped adb, or the value the console refused.
    pub async fn set_network_speed(&self, serial: &str, speed: Speed<'_>) -> Result<(), AdbError> {
        // the console takes upload first: `network speed 1000:500` reads
        // back as 500 kbit/s down, 1000 up
        let arg = match speed {
            Speed::Named(n) => n.to_owned(),
            Speed::Kbps { down, up } => format!("{up}:{down}"),
        };
        self.emu(serial, &["network", "speed", &arg]).await?;
        Ok(())
    }

    /// The network delay: one of [`NETWORK_DELAYS`] by name, or the least
    /// and most latency in ms.
    ///
    /// # Errors
    ///
    /// What stopped adb, or the value the console refused.
    pub async fn set_network_delay(&self, serial: &str, delay: Delay<'_>) -> Result<(), AdbError> {
        let arg = match delay {
            Delay::Named(n) => n.to_owned(),
            Delay::Ms { min, max } => format!("{min}:{max}"),
        };
        self.emu(serial, &["network", "delay", &arg]).await?;
        Ok(())
    }

    /// Airplane mode, the system's own switch: every radio off.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_airplane_mode(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let v = if on { "enable" } else { "disable" };
        self.shell(serial, &["cmd", "connectivity", "airplane-mode", v])
            .await?;
        Ok(())
    }

    /// The battery's charge, 0 to 100 percent.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_battery_level(&self, serial: &str, percent: u8) -> Result<(), AdbError> {
        self.emu(serial, &["power", "capacity", &percent.to_string()])
            .await?;
        Ok(())
    }

    /// Plugged in and charging, or unplugged and draining: the charger and
    /// the battery's status together, as an app reads them.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_charging(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let (ac, status) = if on {
            ("on", "charging")
        } else {
            ("off", "discharging")
        };
        self.emu(serial, &["power", "ac", ac]).await?;
        self.emu(serial, &["power", "status", status]).await?;
        Ok(())
    }

    /// Battery saver. The system turns it off while the device charges
    /// and does not turn it on then: measured on an API 36 emulator,
    /// `cmd power set-mode 1` on the charger leaves it off.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_battery_saver(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let v = if on { "1" } else { "0" };
        self.shell(serial, &["cmd", "power", "set-mode", v]).await?;
        Ok(())
    }

    /// The developer option "Don't keep activities": every activity the
    /// user leaves is destroyed. The setting alone is read only when the
    /// system starts (measured on an API 36 emulator: with it written, an
    /// activity left for home is stopped, not destroyed), so this makes the
    /// call Settings makes, as the shell user, who holds its permission.
    ///
    /// # Errors
    ///
    /// What stopped adb, or the call's own refusal.
    pub async fn set_always_finish_activities(
        &self,
        serial: &str,
        on: bool,
    ) -> Result<(), AdbError> {
        let out = self
            .shell_call(serial, &["always-finish", if on { "1" } else { "0" }])
            .await?;
        if out.trim() == "OK" {
            Ok(())
        } else {
            Err(AdbError::Malformed {
                subcommand: "app_process SmixShell always-finish".into(),
                detail: out.trim().to_owned(),
            })
        }
    }

    /// Run [`SHELL_DEX`] with `args` as the shell user: pushed to a path of
    /// this process's own, run through `app_process`, removed.
    async fn shell_call(&self, serial: &str, args: &[&str]) -> Result<String, AdbError> {
        let name = format!("smix-shell-{}.dex", std::process::id());
        let local = std::env::temp_dir().join(&name);
        std::fs::write(&local, SHELL_DEX).map_err(|e| AdbError::Malformed {
            subcommand: "write the shell dex".into(),
            detail: format!("{}: {e}", local.display()),
        })?;
        let remote = format!("/data/local/tmp/{name}");
        let pushed = self.push(serial, &local, &remote).await;
        let _ = std::fs::remove_file(&local);
        pushed?;
        let classpath = format!("CLASSPATH={remote}");
        let mut argv = vec![
            classpath.as_str(),
            "app_process",
            "/system/bin",
            "SmixShell",
        ];
        argv.extend_from_slice(args);
        let out = self.shell(serial, &argv).await;
        self.shell(serial, &["rm", "-f", &remote]).await?;
        out
    }

    /// How many cached (background) processes the system keeps, the limit
    /// the developer option "Background process limit" sets, or the
    /// system's own with `None`. Settings' option holds it only until a
    /// restart; this is the activity manager's configuration, which the
    /// system reads at once and keeps.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_background_process_limit(
        &self,
        serial: &str,
        limit: Option<u32>,
    ) -> Result<(), AdbError> {
        let n = limit.map(|l| l.to_string());
        let args: Vec<&str> = match &n {
            Some(n) => vec![
                "device_config",
                "put",
                "activity_manager",
                "max_cached_processes",
                n,
            ],
            None => vec![
                "device_config",
                "delete",
                "activity_manager",
                "max_cached_processes",
            ],
        };
        self.shell(serial, &args).await?;
        Ok(())
    }

    /// Auto-rotate: on, the screen turns with the device; off, it keeps
    /// the rotation it has.
    ///
    /// # Errors
    ///
    /// What stopped adb.
    pub async fn set_auto_rotate(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let v = if on { "1" } else { "0" };
        self.put_setting(serial, "system", "accelerometer_rotation", Some(v))
            .await
    }
}

/// A network speed to set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed<'a> {
    Named(&'a str),
    Kbps { down: u64, up: u64 },
}

/// A network delay to set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delay<'a> {
    Named(&'a str),
    Ms { min: u32, max: u32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_status_reads_as_its_four_numbers() {
        let out = "Current network status:\n  download speed:     500000 bits/s (61.0 KB/s)\n  \
                   upload speed:      1000000 bits/s (122.1 KB/s)\n  minimum latency:  100 ms\n  \
                   maximum latency:  300 ms\nOK\n";
        assert_eq!(
            network_of(out),
            Some(Network {
                download_bps: 500_000,
                upload_bps: 1_000_000,
                min_latency_ms: 100,
                max_latency_ms: 300,
            })
        );
        assert_eq!(network_of("OK\n"), None);
    }
}

//! Waiting for an emulator smix started to finish booting.

use std::path::Path;

use crate::{AdbClient, AdbError, wait};

/// The line the emulator prints on its console once the guest has booted.
const CONSOLE_BOOTED: &str = "Boot completed";

impl AdbClient {
    /// Poll until Android says it finished booting and the emulator's own
    /// console says so too.
    ///
    /// `sys.boot_completed` alone is not enough. adb lists a device well
    /// before it is 1, and an emulator restoring its boot snapshot already
    /// reads 1 while its adb connection is about to drop and come back:
    /// measured on an Apple-silicon host, the snapshot's 1 came about ten
    /// seconds before the emulator printed that it had booted, and the
    /// device left adb's list in between. A runner started in that window
    /// loses its instrumentation. `console_log` is the file smix sent the
    /// emulator's output to when it started it.
    pub async fn wait_for_boot(
        &self,
        serial: &str,
        console_log: &Path,
        within: std::time::Duration,
    ) -> Result<(), AdbError> {
        let deadline = wait::Deadline::after(within);
        loop {
            let look = deadline.look();
            let printed = std::fs::read_to_string(console_log).unwrap_or_default();
            if console_says_booted(&printed)
                && let Ok((out, _)) = self
                    .run_capture(Some(serial), "shell", &["getprop", "sys.boot_completed"])
                    .await
                && out.trim() == "1"
            {
                return Ok(());
            }
            if deadline.passed_by(look) {
                let detail = if console_says_booted(&printed) {
                    format!("{serial} did not report a completed boot")
                } else {
                    format!(
                        "the emulator never printed `{CONSOLE_BOOTED}` to {}",
                        console_log.display()
                    )
                };
                return Err(AdbError::Malformed {
                    subcommand: "getprop sys.boot_completed".to_string(),
                    detail,
                });
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
}

fn console_says_booted(printed: &str) -> bool {
    printed.lines().any(|line| line.contains(CONSOLE_BOOTED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_loaded_is_not_booted() {
        let printed = "INFO         | Loading snapshot 'default_boot'...\n\
                       INFO         | Successfully loaded snapshot 'default_boot' using 3137 ms\n";
        assert!(!console_says_booted(printed));
    }

    #[test]
    fn the_emulators_boot_line_is_booted() {
        let printed = "INFO         | Successfully loaded snapshot 'default_boot' using 3137 ms\n\
                       INFO         | Boot completed in 20226 ms\n";
        assert!(console_says_booted(printed));
    }
}

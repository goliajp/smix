//! Waiting for an emulator smix started to finish booting.

use crate::{AdbClient, AdbError, wait};

impl AdbClient {
    /// Poll until the device answers and Android says it finished booting.
    ///
    /// Two conditions, not one: adb lists a device well before
    /// `sys.boot_completed` is 1, and a command sent in that window fails
    /// in ways that read like the app's fault.
    pub async fn wait_for_boot(
        &self,
        serial: &str,
        within: std::time::Duration,
    ) -> Result<(), AdbError> {
        let deadline = wait::Deadline::after(within);
        loop {
            let look = deadline.look();
            if let Ok((out, _)) = self
                .run_capture(Some(serial), "shell", &["getprop", "sys.boot_completed"])
                .await
                && out.trim() == "1"
            {
                return Ok(());
            }
            if deadline.passed_by(look) {
                return Err(AdbError::Malformed {
                    subcommand: "getprop sys.boot_completed".to_string(),
                    detail: format!("{serial} did not report a completed boot"),
                });
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
}

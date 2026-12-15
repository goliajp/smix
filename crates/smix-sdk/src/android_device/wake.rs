use super::*;

impl AndroidDeviceControl {
    pub(super) async fn wake_inner(&self, serial: &str) -> Result<(), DeviceControlError> {
        use smix_adb::Wakefulness;

        self.client
            .wake(serial)
            .await
            .map_err(|e| adb_to_simctl_err(e, "input keyevent KEYCODE_WAKEUP"))?;
        let budget = smix_driver::poll::Budget::new(WAKE_BUDGET);
        let mut last;
        loop {
            let look = budget.look();
            last = self
                .client
                .wakefulness(serial)
                .await
                .map_err(|e| adb_to_simctl_err(e, "dumpsys power"))?;
            if last == Some(Wakefulness::Awake) {
                return Ok(());
            }
            if budget.spent_by(look) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        Err(DeviceControlError::non_zero_exit(
            "wake",
            -1,
            format!(
                "the screen did not come on within {:?}: dumpsys power last said {}",
                WAKE_BUDGET,
                match last {
                    Some(w) => format!("mWakefulness={w:?}"),
                    // Not the same as asleep, and saying so keeps a
                    // caller from hunting a power problem that is
                    // really a dump this could not read.
                    None => "nothing it could read".to_string(),
                }
            ),
        ))
    }
}

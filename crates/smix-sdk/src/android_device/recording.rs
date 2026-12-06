use super::*;

impl AndroidDeviceControl {
    pub(super) async fn start_recording_inner(
        &self,
        serial: &str,
        output_path: &Path,
    ) -> Result<(), DeviceControlError> {
        let mut guard = self.recording.lock().await;
        if guard.is_some() {
            return Err(DeviceControlError::non_zero_exit(
                "screenrecord",
                -1,
                "a recording is already in progress (call stop_recording first)",
            ));
        }
        *guard = Some(
            self.client
                .start_recording(serial, output_path)
                .await
                .map_err(|e| adb_to_simctl_err(e, "screenrecord"))?,
        );
        Ok(())
    }

    pub(super) async fn stop_recording_inner(&self) -> Result<(), DeviceControlError> {
        let mut guard = self.recording.lock().await;
        let rec = guard.take().ok_or_else(|| {
            DeviceControlError::non_zero_exit(
                "screenrecord",
                -1,
                "no recording in progress (call start_recording first)",
            )
        })?;

        rec.finish()
            .await
            .map_err(|e| adb_to_simctl_err(e, "screenrecord"))
    }
}

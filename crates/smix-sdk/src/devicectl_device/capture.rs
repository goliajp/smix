use super::*;

impl DevicectlClient {
    pub(super) async fn screenshot_bytes(&self) -> Result<Vec<u8>, DeviceControlError> {
        // devicectl writes a file and reports it in JSON; the trait
        // hands back bytes. So: two scratch paths, one call, read, clean
        // up — on the error paths too, since a failed capture can still
        // have left a file behind.
        let (image, report) = capture_scratch("png");
        let outcome = async {
            run(&self.argv(DevicectlVerb::Screenshot {
                destination: &image.to_string_lossy(),
                json_output: &report.to_string_lossy(),
            }))
            .await?;
            parse_screenshot_result(&tokio::fs::read_to_string(&report).await?)?;
            Ok(tokio::fs::read(&image).await?)
        }
        .await;
        let _ = tokio::fs::remove_file(&image).await; // absent on the error paths; nothing to report
        let _ = tokio::fs::remove_file(&report).await; // same
        outcome
    }
}

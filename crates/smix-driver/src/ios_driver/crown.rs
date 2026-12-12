use crate::*;

impl IosDriver {
    /// Turn the watch's crown `rotations` times.
    pub(crate) async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        // the device says what it is when it has no crown; that sentence is
        // the whole answer
        let Err(e) = self.runner.rotate_crown(rotations, velocity).await else {
            return Ok(());
        };
        let failed = |e| match e {
            RunnerTransportError::RefusedNaming { kind, saw, .. }
                if kind == "unsupported_on_platform" =>
            {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("rotateCrown: {saw}"),
                    ..FailureInit::caused_by(smix_error::Cause::Flow)
                })
            }
            e => crate::transport_to_failure(e),
        };
        Err(self.failed_as(e, failed).await)
    }
}

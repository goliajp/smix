use crate::*;
use smix_input::platform_refusal::{NO_CROWN, SCROLL_INSTEAD};

impl IosDriver {
    /// Turn the watch's crown `rotations` times.
    pub(crate) async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        let Err(e) = self.runner.rotate_crown(rotations, velocity).await else {
            return Ok(());
        };
        let failed = |e| {
            platform_refusal::told(
                e,
                "/rotate-crown",
                (NO_CROWN, SCROLL_INSTEAD),
                crate::transport_to_failure,
            )
        };
        Err(self.failed_as(e, failed).await)
    }
}

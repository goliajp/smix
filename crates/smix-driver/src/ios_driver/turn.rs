use crate::*;

impl IosDriver {
    /// Rotate sim via swift `XCUIDevice.shared.orientation`. Routes to
    /// the runner-client `set_orientation` → POST /set-orientation.
    pub async fn set_orientation(
        &self,
        orientation: Orientation,
    ) -> Result<(), ExpectationFailure> {
        self.told(self.runner.set_orientation(orientation.as_wire()).await)
            .await?;
        Ok(())
    }

    /// Turn the device and say what the runner read of it: a turn the
    /// device reported otherwise is that read, not a failure.
    pub async fn turn(&self, orientation: Orientation) -> Result<TurnAnswer, ExpectationFailure> {
        self.told(self.runner.turn_answer(orientation.as_wire()).await)
            .await
    }
}

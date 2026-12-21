use crate::*;

impl IosDriver {
    /// Turn the device and say what the runner read of it: a turn the
    /// device reported otherwise is that read, not a failure.
    pub async fn turn(&self, orientation: Orientation) -> Result<TurnAnswer, ExpectationFailure> {
        self.told(self.runner.turn_answer(orientation.as_wire()).await)
            .await
    }
}

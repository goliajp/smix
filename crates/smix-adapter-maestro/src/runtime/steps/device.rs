//! Location, orientation, environment and window of the device.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    pub(crate) async fn run_device_step(&mut self, step: &Step) -> Result<RunStepReport, RunError> {
        match step {
            Step::SetWindowSize(crate::SetWindowSizeArgs { size }) => {
                // the app the flow last launched, its appId before any launch
                self.app
                    .set_window_size(self.last_bundle.as_deref(), *size)
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetLocation(crate::SetLocationArgs {
                latitude,
                longitude,
            }) => {
                self.app.set_location(*latitude, *longitude).await?;
                Ok(RunStepReport::Ok)
            }
            Step::ClearLocation => {
                self.app.clear_location().await?;
                Ok(RunStepReport::Ok)
            }
            Step::Travel(crate::TravelArgs { points, speed_mps }) => {
                self.app.travel(points, *speed_mps).await?;
                Ok(RunStepReport::Ok)
            }
            Step::AddMedia(crate::AddMediaArgs { paths }) => {
                self.app.add_media(paths).await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetOrientation(crate::SetOrientationArgs { orientation }) => {
                self.app.set_orientation(*orientation).await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetEnvironment(crate::SetEnvironmentArgs { settings }) => {
                self.set_environment(settings).await
            }
            Step::SetPosture(crate::SetPostureArgs { posture }) => {
                self.app.set_posture(*posture).await?;
                Ok(RunStepReport::Ok)
            }
            Step::RotateCrown(crate::RotateCrownArgs {
                rotations,
                velocity,
            }) => {
                self.app.rotate_crown(*rotations, *velocity).await?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only device steps here"),
        }
    }
}

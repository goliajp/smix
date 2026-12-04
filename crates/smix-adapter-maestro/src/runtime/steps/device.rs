//! Location, orientation, environment and window of the device.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    pub(crate) async fn run_device_step(&mut self, step: &Step) -> Result<RunStepReport, RunError> {
        match step {
            Step::SetWindowSize { size } => {
                // the app the flow last launched, its appId before any launch
                self.app
                    .set_window_size(self.last_bundle.as_deref(), *size)
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetLocation {
                latitude,
                longitude,
            } => {
                self.app.set_location(*latitude, *longitude).await?;
                Ok(RunStepReport::Ok)
            }
            Step::ClearLocation => {
                self.app.clear_location().await?;
                Ok(RunStepReport::Ok)
            }
            Step::Travel { points, speed_mps } => {
                self.app.travel(points, *speed_mps).await?;
                Ok(RunStepReport::Ok)
            }
            Step::AddMedia { paths } => {
                self.app.add_media(paths).await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetOrientation { orientation } => {
                self.app.set_orientation(*orientation).await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetEnvironment { settings } => self.set_environment(settings).await,
            Step::SetPosture { posture } => {
                self.app.set_posture(*posture).await?;
                Ok(RunStepReport::Ok)
            }
            Step::RotateCrown {
                rotations,
                velocity,
            } => {
                self.app.rotate_crown(*rotations, *velocity).await?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only device steps here"),
        }
    }
}

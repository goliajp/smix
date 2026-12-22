use crate::*;

impl App {
    /// Open a runner session in place, keeping ownership of the `App`.
    /// Same wire call + client mutation as [`Self::open_session`], but
    /// does not consume `self` into a [`Session`]. For long-lived shared
    /// `App` holders (the MCP server, the real-sim harness) that drive
    /// through `&App` and so cannot move into a `Session`. After this the
    /// iOS session guard on every driving verb is satisfied (v2 break #1).
    pub async fn open_session_in_place(
        &mut self,
        bundle_id: &str,
        activate: bool,
    ) -> Result<(), ExpectationFailure> {
        self.open_session_inner(bundle_id, activate)
            .await
            .map(|_| ())
    }

    /// Point the driving verbs at `bundle_id`, in the way of the platform
    /// this app drives: [`Self::open_session_in_place`] on iOS. The Android
    /// runner needs no session, so there every later request names the
    /// package and nothing is sent now; `activate` is iOS's alone.
    ///
    /// # Errors
    ///
    /// What stopped the iOS session from opening.
    pub async fn attach_in_place(
        &mut self,
        bundle_id: &str,
        activate: bool,
    ) -> Result<(), ExpectationFailure> {
        match self.driver.platform() {
            smix_driver::Platform::Ios => self.open_session_in_place(bundle_id, activate).await,
            smix_driver::Platform::Android => {
                self.driver.set_target_bundle_id(bundle_id);
                Ok(())
            }
        }
    }
}

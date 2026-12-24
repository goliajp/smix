//! Asking for a phone's opt-in before the first of several actions: the
//! device control asks at each one, and by then the app has been stopped.

use crate::*;

impl App {
    /// Whether `action` may be done to this app's device now; see
    /// [`DeviceControl::allows`].
    ///
    /// # Errors
    ///
    /// The refusal, with nothing sent to the device.
    pub fn may(&self, action: &str) -> Result<(), ExpectationFailure> {
        self.device
            .allows(self.require_udid()?, action)
            .map_err(simctl_to_failure)
    }

    /// Open `url`, on which the app wipes its own data. What the app does
    /// with a URL is not visible from here, so this is the way to say so:
    /// a physical device is asked for its opt-in first.
    ///
    /// # Errors
    ///
    /// The refusal, or what stopped the URL from being opened.
    pub async fn reset_app_data_at(&self, url: &str) -> Result<(), ExpectationFailure> {
        self.may(consent::RESET_APP_DATA)?;
        self.open_url(url).await
    }

    pub(super) fn may_run(&self, ops: &[LaunchFreshOp]) -> Result<(), ExpectationFailure> {
        ops.iter()
            .filter_map(LaunchFreshOp::asks_for)
            .try_for_each(|action| self.may(action))
    }

    /// Whether the app's platform can be given `args`, asked before the app
    /// is stopped or cleared for a launch that would then be refused.
    pub(super) fn may_be_given(&self, args: &[String]) -> Result<(), ExpectationFailure> {
        if self.device.platform() == smix_driver::Platform::Android {
            crate::android_device::launch_extras(args).map_err(simctl_to_failure)?;
        }
        Ok(())
    }

    /// The plan for this app. CLI-injected config decides a forced
    /// reinstall; a caller with none falls back to the environment.
    pub(super) fn planned_launch_fresh(
        &self,
        clear_state: bool,
        clear_keychain: bool,
        app_path: Option<&str>,
    ) -> (Vec<LaunchFreshOp>, Vec<String>) {
        let force_reinstall = self.launch_fresh_force_reinstall.unwrap_or_else(|| {
            std::env::var("SMIX_LAUNCH_FRESH_FORCE_REINSTALL")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
        });
        plan_launch_fresh_calls_v2(clear_state, clear_keychain, app_path, force_reinstall)
    }
}

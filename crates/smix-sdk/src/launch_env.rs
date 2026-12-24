//! A launch whose process is started with environment variables.

use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use smix_driver::ReadOutcome;
use smix_simctl::registry::DeviceKind;

use crate::{App, Permission, PermissionAction};

/// Typed shape of maestro yaml `launchApp:` mapping. Adapter assembles this
/// from yaml fields; SDK consumes it in [`App::launch_app_with_options`].
/// Covers maestro `launchApp.permissions / arguments / stopApp`.
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchAppOptions {
    pub bundle_id: String,
    pub clear_state: bool,
    pub clear_keychain: bool,
    /// Launch arguments: the process's own on iOS; on Android string
    /// extras of the intent, a name and then its value, an even number.
    pub arguments: Vec<String>,
    /// Permission directives applied in declaration order BEFORE launch.
    ///
    /// The cross-platform [`Permission`], not the iOS spelling. It was
    /// the iOS one until 10.2, which made this whole path — yaml key to
    /// backend — unable to carry a permission iOS has no word for:
    /// `storage` is implemented in the Android backend and a flow could
    /// not name it.
    pub permissions: Vec<(Permission, PermissionAction)>,
    /// App bundle path for clear_state / clear_keychain wipe — mirrors the
    /// `launch_fresh::app_path` parameter; usually populated by the
    /// adapter from `SMIX_APP_PATH_<NORMALIZED_BUNDLE>` env.
    pub app_path: Option<String>,
    /// Variables the app's process is started with (`TZ` for a flow's
    /// time zone). iOS simulators only, where it is a launch's to say;
    /// any other device refuses a non-empty list.
    pub environment: Vec<(String, String)>,
    /// Android launch activity override.
    ///
    /// `None` means "ask the device": the Android runner resolves the
    /// package's launcher activity through the package manager. Set
    /// only when an app has more than one entry point and the flow
    /// wants a specific one. iOS ignores it — a bundle id already
    /// names what to launch.
    pub launch_activity: Option<String>,
    /// The app expected in front after the launch, when the launched app
    /// hands over to another; `None` expects the launched app itself.
    pub front: Option<String>,
}

impl App {
    /// Start the app again with `opts.environment` set: the launch before
    /// this one cleared or started it the ordinary way, and only
    /// `simctl launch` can hand a process its variables. The stop between
    /// the two is read back, and a stop read as not done fails before the
    /// second start; what it leaves to say is returned.
    pub(crate) async fn relaunch_with_environment(
        &self,
        udid: &str,
        opts: &LaunchAppOptions,
    ) -> Result<Option<String>, ExpectationFailure> {
        if self.device.platform() != smix_driver::Platform::Ios || udid.starts_with("emulator-") {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "launchApp: starting an app with environment variables is an iOS \
                          simulator's; this device sets those settings itself"
                    .into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        }
        // the launch just before started it, and it has to end before the relaunch carries the env
        self.device
            .terminate(udid, &opts.bundle_id)
            .await
            .map_err(crate::simctl_to_failure)?;
        let stop = self
            .read_stop(udid, DeviceKind::Simulator, &opts.bundle_id)
            .await;
        let said = match stop.verdict {
            Ok(()) => None,
            Err(not) if not.read_outcome() == ReadOutcome::Unread => Some(format!(
                "launchApp: stopping {} before the start with its environment: {}",
                opts.bundle_id,
                not.why()
            )),
            Err(not) => return Err(crate::lifecycle_read::stop_failed(&opts.bundle_id, &not)),
        };
        self.lifecycle_reads()
            .launch_with_environment(udid, &opts.bundle_id, &opts.arguments, &opts.environment)
            .await?;
        Ok(said)
    }
}

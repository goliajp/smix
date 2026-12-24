//! The launch, the foreground and the stop, each with its read back.

use crate::lifecycle_read::{
    self, Asked, DeviceReads, Drew, LaunchRead, Launched, LifecycleReads, StopRead,
};
use crate::*;
use smix_simctl::registry::DeviceKind;

impl App {
    /// What the reads ask: the device, unless this `App` was given others.
    pub(crate) fn lifecycle_reads(&self) -> &dyn LifecycleReads {
        match &self.reads {
            Some(reads) => reads.as_ref(),
            None => &DeviceReads,
        }
    }

    /// Ask `reads` instead of the device in the launch and stop reads.
    #[cfg(test)]
    pub(crate) fn with_reads(mut self, reads: std::sync::Arc<dyn LifecycleReads>) -> Self {
        self.reads = Some(reads);
        self
    }

    /// The kind of device this `App` drives.
    pub(crate) fn device_kind(&self, udid: &str) -> DeviceKind {
        match (self.device.platform(), self.device.is_physical(udid)) {
            (smix_driver::Platform::Ios, _) if self.is_physical_apple() => DeviceKind::PhysicalIos,
            (smix_driver::Platform::Ios, _) => DeviceKind::Simulator,
            (smix_driver::Platform::Android, true) => DeviceKind::PhysicalAndroid,
            (smix_driver::Platform::Android, false) => DeviceKind::Emulator,
        }
    }

    /// Launch as [`Self::launch_app_with_options`] does and read whether the
    /// app is in front after it. A launch that could not be made, and a stop
    /// before it read as not done, are errors; the read is the result's.
    ///
    /// # Errors
    ///
    /// What stopped the launch.
    pub async fn launch_and_read(
        &self,
        opts: &LaunchAppOptions,
    ) -> Result<Launched, ExpectationFailure> {
        let udid = self.require_udid()?.to_owned();
        let (warnings, drew) = self.launch_unread(&udid, opts).await?;
        let appearing = std::time::Instant::now();
        let front = opts.front.as_deref();
        let read = self.read_launch(&udid, &opts.bundle_id, front, drew).await;
        if self.device.platform() == smix_driver::Platform::Ios {
            smix_driver::phases::mark("appear", appearing);
        }
        Ok(Launched { warnings, read })
    }

    /// Start `bundle_id` as it is, running or not, and read whether it is in
    /// front after it: no stop before the start, no state cleared.
    ///
    /// # Errors
    ///
    /// What stopped the start.
    pub async fn start_and_read(&self, bundle_id: &str) -> Result<Launched, ExpectationFailure> {
        let udid = self.require_udid()?.to_owned();
        self.device
            .launch_with_args(&udid, bundle_id, &[], None)
            .await
            .map_err(simctl_to_failure)?;
        let launched = self.device.take_launched(&udid).await;
        let warnings = Vec::from_iter(
            launched
                .as_ref()
                .and_then(|l| crate::android_device::not_drawn_note(bundle_id, l)),
        );
        let read = self
            .read_launch(&udid, bundle_id, None, Drew::of(launched.as_ref()))
            .await;
        Ok(Launched { warnings, read })
    }

    /// Bring `bundle_id` to the front as [`Self::foreground`] does and read
    /// whether it, or `front` when given, is there. The runner's start says
    /// nothing of a draw, so none is taken as confirmed.
    ///
    /// # Errors
    ///
    /// What stopped the app from being brought forward.
    pub async fn foreground_and_read(
        &self,
        bundle_id: &str,
        front: Option<&str>,
    ) -> Result<LaunchRead, ExpectationFailure> {
        self.foreground(bundle_id).await?;
        let udid = self.require_udid()?.to_owned();
        Ok(self
            .read_launch(&udid, bundle_id, front, Drew::NotConfirmed)
            .await)
    }

    /// End `bundle_id` and read whether it has ended. On a physical iPhone
    /// or iPad the runner ends the app of its session and reads its state.
    ///
    /// # Errors
    ///
    /// What stopped the app from being ended.
    pub async fn stop_and_read(&self, bundle_id: &str) -> Result<StopRead, ExpectationFailure> {
        let udid = self.require_udid()?;
        if self.is_physical_apple() {
            let (runner, session_id) = self.phone_session(bundle_id)?;
            return super::stop::stop_through_runner(runner, session_id, bundle_id).await;
        }
        self.device
            .terminate(udid, bundle_id)
            .await
            .map_err(simctl_to_failure)?;
        Ok(self
            .read_stop(udid, self.device_kind(udid), bundle_id)
            .await)
    }

    pub(crate) async fn read_stop(&self, udid: &str, kind: DeviceKind, app: &str) -> StopRead {
        let asked = Asked::of(udid, kind, app, self.driver.runner_client());
        lifecycle_read::stopped_with(&asked, self.lifecycle_reads()).await
    }

    async fn read_launch(
        &self,
        udid: &str,
        app: &str,
        front: Option<&str>,
        drew: Drew,
    ) -> LaunchRead {
        let asked = Asked::of(
            udid,
            self.device_kind(udid),
            app,
            self.driver.runner_client(),
        )
        .in_front(front.unwrap_or(app))
        .drew(drew);
        lifecycle_read::launched_with(&asked, self.lifecycle_reads()).await
    }

    /// The launch of [`Self::launch_and_read`] before its read: the warnings
    /// so far, and whether the app drew.
    pub(crate) async fn launch_unread(
        &self,
        udid: &str,
        opts: &LaunchAppOptions,
    ) -> Result<(Vec<String>, Drew), ExpectationFailure> {
        let app_path = opts.app_path.as_deref();
        let (ops, _) = self.planned_launch_fresh(opts.clear_state, opts.clear_keychain, app_path);
        self.may_run(&ops)?;
        self.may_be_given(&opts.arguments)?;
        let began = std::time::Instant::now();
        for (perm, action) in &opts.permissions {
            self.set_permission(&opts.bundle_id, *perm, *action).await?;
        }
        if !opts.permissions.is_empty() {
            smix_driver::phases::mark("permissions", began);
        }
        let launching = std::time::Instant::now();
        let mut warnings = if opts.clear_state || opts.clear_keychain {
            self.launch_fresh(
                &opts.bundle_id,
                opts.clear_state,
                opts.clear_keychain,
                app_path,
                &opts.arguments,
            )
            .await?
        } else {
            let warnings = Vec::from_iter(self.stop_before_launch(&opts.bundle_id).await?);
            self.device
                .launch_with_args(
                    udid,
                    &opts.bundle_id,
                    &opts.arguments,
                    opts.launch_activity.as_deref(),
                )
                .await
                .map(|_| ())
                .map_err(simctl_to_failure)?;
            warnings
        };
        let launched = self.device.take_launched(udid).await;
        if !opts.environment.is_empty() {
            warnings.extend(self.relaunch_with_environment(udid, opts).await?);
        }
        smix_driver::phases::mark("launch", launching);
        if let Some(note) = launched
            .as_ref()
            .and_then(|l| crate::android_device::not_drawn_note(&opts.bundle_id, l))
        {
            warnings.push(note);
        }
        Ok((warnings, Drew::of(launched.as_ref())))
    }
}

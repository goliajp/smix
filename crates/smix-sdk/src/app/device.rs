use crate::*;

impl App {
    /// Hold the device at one coordinate. Maestro `setLocation: { latitude,
    /// longitude }`. Through the device backend: `simctl location set`, the
    /// emulator console's `geo fix`, or `devicectl device simulate location
    /// coordinate` for a registered iPhone — where it stays until something
    /// outside smix clears it.
    pub async fn set_location(
        &self,
        latitude: f64,
        longitude: f64,
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .location_set(udid, latitude, longitude)
            .await
            .map_err(simctl_to_failure)
    }

    /// Move the device along waypoints. Maestro `travel`.
    /// **Fire-and-return** on every backend that has it: the route is
    /// handed over and this returns while the device keeps travelling. Caller must explicitly
    /// `waitForAnimationToEnd` / sleep if downstream logic depends on
    /// playback completion.
    pub async fn travel(
        &self,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .location_start(udid, points, speed_mps)
            .await
            .map_err(simctl_to_failure)
    }

    /// Stop simulating a location. smix's own verb — maestro has none.
    ///
    /// The way back from [`Self::set_location`] and [`Self::travel`],
    /// which outlive the flow that called them: on a registered iPhone a
    /// coordinate stays until something clears it, and until this
    /// existed that something could not be smix. What each backend can
    /// do is in the platform table — the emulator stops the walk and
    /// leaves the device where it stands, having no real position to
    /// return to.
    pub async fn clear_location(&self) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .location_clear(udid)
            .await
            .map_err(simctl_to_failure)
    }

    /// Add photos / videos / contacts to the sim library. Maestro
    /// `addMedia: <path>` (scalar) or `addMedia: [paths]` (array;
    /// adapter flattens to Vec).
    pub async fn add_media(&self, paths: &[String]) -> Result<(), ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .add_media(udid, paths)
            .await
            .map_err(simctl_to_failure)
    }

    /// Start recording the sim display to `path`. Maestro
    /// `startRecording: <path>`. Spawns `xcrun simctl io recordVideo` as
    /// a long-running child; returns immediately. Errors if a recording
    /// is already in progress (call `stop_recording` first — no silent
    /// no-op).
    pub async fn start_recording(&self, path: &str) -> Result<(), ExpectationFailure> {
        // Recording state owned by IosDeviceControl (was on App).
        // Trait method returns Result<(), DeviceControlError>; double-start
        // surfaces as DeviceControlError::NonZeroExit (mapped here to
        // ExpectationFailure).
        let udid = self.require_udid()?;
        self.device
            .start_recording(udid, std::path::Path::new(path))
            .await
            .map_err(|e| {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("start_recording: {e}"),
                    suggestions: vec!["Call stop_recording before starting a new one".to_string()],
                    ..FailureInit::caused_by(smix_error::Cause::Flow)
                })
            })
    }

    /// Stop the active recording (SIGINT-and-wait simctl child; flushes
    /// mp4 trailer). Maestro `stopRecording`. Errors if no recording is
    /// active — explicit DriverError + hint, not a silent no-op.
    pub async fn stop_recording(&self) -> Result<(), ExpectationFailure> {
        // Delegate to DeviceControl::stop_recording.
        self.device.stop_recording().await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("stop_recording: {e}"),
                suggestions: vec![
                    "Add a `- startRecording: <path>` step before this `stopRecording`".to_string(),
                ],
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })
    }

    /// Rotate sim. Maestro `setOrientation: portrait |
    /// portraitUpsideDown | landscapeLeft | landscapeRight`.
    /// Walks `driver.set_orientation` → POST /set-orientation → swift
    /// `XCUIDevice.shared.orientation`, which the iOS runner reads back
    /// until it is the one asked for: a turn the device reported otherwise
    /// fails, naming the orientation it reported. That is the device's
    /// orientation, not the app's layout: an app that stays portrait still
    /// passes.
    ///
    /// A foldable simulator ignores `XCUIDevice.orientation`, folded or
    /// not, so on one the turn goes through
    /// [`SimctlClient::turn_foldable`] instead and is read back from the
    /// device; a facing its posture cannot reach is refused by name.
    pub async fn set_orientation(
        &self,
        orientation: MaestroOrientation,
    ) -> Result<(), ExpectationFailure> {
        if let (Some(simctl), Some(udid)) = (self.device.as_ios_simctl(), self.udid.as_deref()) {
            use smix_simctl::posture::{Facing, Turned};
            let facing = match orientation {
                MaestroOrientation::Portrait => Facing::Portrait,
                MaestroOrientation::PortraitUpsideDown => Facing::PortraitUpsideDown,
                MaestroOrientation::LandscapeLeft => Facing::LandscapeLeft,
                MaestroOrientation::LandscapeRight => Facing::LandscapeRight,
            };
            match simctl.turn_foldable(udid, facing).await {
                Ok(Turned::Done) => return Ok(()),
                // a step fails on a turn it could not read back
                Ok(Turned::ReadOtherwise { why, .. }) => {
                    return Err(simctl_to_failure(
                        smix_simctl::DeviceControlError::Posture {
                            udid: udid.to_string(),
                            posture: facing.devicectl_name(),
                            detail: why,
                        },
                    ));
                }
                Ok(Turned::NotRead(detail)) => {
                    return Err(simctl_to_failure(
                        smix_simctl::DeviceControlError::Posture {
                            udid: udid.to_string(),
                            posture: facing.devicectl_name(),
                            detail,
                        },
                    ));
                }
                Ok(Turned::NotFoldable | Turned::CannotTell) => {}
                Err(e) => return Err(simctl_to_failure(e)),
            }
        }
        // an emulator is laid as well, so an activity that follows the
        // sensor rather than the user's rotation turns with the runner's turn
        if let Some(serial) = self.udid.as_deref()
            && self.device.platform() == smix_driver::Platform::Android
            && smix_simctl::registry::is_emulator_serial(serial)
        {
            self.device
                .lay_for_orientation(serial, orientation.to_driver())
                .await
                .map_err(simctl_to_failure)?;
        }
        self.driving()?
            .set_orientation(orientation.to_driver())
            .await
    }

    /// Batch permission setter. Maestro `setPermissions: { camera:
    /// allow, location: deny, ... }` (top-level command, distinct from
    /// `launchApp.permissions`). Reuses `set_permission` per entry
    /// (sequential apply; fail-fast on first error).
    pub async fn set_permissions(
        &self,
        bundle_id: &str,
        permissions: &[(Permission, PermissionAction)],
    ) -> Result<(), ExpectationFailure> {
        for (perm, action) in permissions {
            self.set_permission(bundle_id, *perm, *action).await?;
        }
        Ok(())
    }

    /// Look for a matching element for `look_for` (zero is one look) and write
    /// its text to the device pasteboard: maestro's `copyTextFrom:`. Field priority
    /// is maestro's iOS one, `value → text → label`; all three empty is `AssertionFailed`.
    pub async fn copy_text_from(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let node = self
            .driving()?
            .wait_for(selector, look_for, None)
            .await
            .map_err(|mut e| {
                if e.code == FailureCode::Timeout || e.code == FailureCode::ElementNotFound {
                    e.code = FailureCode::ElementNotFound;
                    e.cause = e.code.usual_cause();
                    e.message = format!(
                        "copy_text_from: no element matched — {}",
                        describe_selector(selector)
                    );
                }
                e
            })?;
        let extracted = node
            .value
            .clone()
            .or_else(|| node.text.clone())
            .or_else(|| node.label.clone())
            .unwrap_or_default();
        if extracted.is_empty() {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::AssertionFailed),
                message: format!(
                    "copy_text_from: matched element carries no extractable text \
                     (value/text/label all empty) — {}",
                    describe_selector(selector)
                ),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
            }));
        }
        self.set_clipboard(&extracted).await
    }

    // ---- Capsule helper ----------------------

    /// Start Capsule recording — triggers the UITest runner
    /// `EventRecorder.installSwizzle` registration path (if
    /// `TEST_RUNNER_SMIX_RECORD_ENABLED=1` is set in the env) and
    /// clears the SDK-internal issued-action ledger. **The runner
    /// must be started with `TEST_RUNNER_SMIX_RECORD_ENABLED=1`**;
    /// otherwise swift-side `recordEnabled` is false, `installSwizzle`
    /// is skipped, and `/record/start` returns 404.
    pub async fn start_capsule_recording(&self) -> Result<(), ExpectationFailure> {
        // Capsule recording uses HttpRunnerClient::start_record which
        // is iOS-specific (XCUITest EventRecorder swizzle path).
        // Android impl will use a different mechanism.
        let ios = self.driver.as_ios_driver().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "start_capsule_recording: iOS-only API".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        ios.runner().start_record().await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("start_record failed: {e}"),
                hint: Some(
                    "ensure the runner was started with TEST_RUNNER_SMIX_RECORD_ENABLED=1".into(),
                ),
                ..FailureInit::caused_by(smix_error::Cause::Host)
            })
        })?;
        self.ledger.clear();
        // start_capsule_recording is itself an SDK-decision-layer act;
        // record it as an anchor so reconciliation attributes any
        // 1018 focus-change events during fixture lifecycle settle
        // (firstResponder reset after swizzle install, etc.) to this
        // action within the window, avoiding spurious unattributed
        // reports.
        self.ledger.record_capsule_start(now_ms());
        Ok(())
    }

    /// Stop recording and reconcile. `window_ms = None` uses
    /// [`DEFAULT_RECONCILE_WINDOW_MS`] (500 ms). Returned
    /// [`CapsuleReconciliation`] includes the full
    /// `unattributed_events` detail.
    pub async fn stop_capsule_recording_and_reconcile(
        &self,
        window_ms: Option<u64>,
    ) -> Result<CapsuleReconciliation, ExpectationFailure> {
        // iOS-only via Driver::as_ios_driver downcast.
        let ios = self.driver.as_ios_driver().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "stop_capsule_recording_and_reconcile: iOS-only API".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let events = ios.runner().stop_record().await.map_err(|e| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("stop_record failed: {e}"),
                no_runner_answered: smix_driver::no_runner_answered(&e),
                ..FailureInit::caused_by(smix_driver::transport_cause(&e))
            })
        })?;
        let issued = self.ledger.get_all();
        Ok(reconcile(
            &issued,
            &events,
            window_ms.unwrap_or(DEFAULT_RECONCILE_WINDOW_MS),
        ))
    }
}

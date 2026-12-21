use crate::*;

impl App {
    /// Construct from a fully-wired driver + simctl client. Use this when
    /// you already manage Cell / UDID lifecycle externally.
    ///
    /// Back-compat constructor: still accepts `SimctlDriver` (alias to
    /// `IosDriver`) and `SimctlClient`; internally wraps into
    /// `Box<dyn Driver>` and `Box::new(IosDeviceControl::with_client(...))`.
    pub fn new(driver: SimctlDriver, simctl: SimctlClient) -> Self {
        App {
            driver: Box::new(driver),
            device: user_state::guarded(Box::new(IosDeviceControl::with_client(simctl))),
            udid: None,
            ledger: IssuedLedger::new(),
            assert_screenshot_strict: None,
            launch_fresh_force_reinstall: None,
            lease: None,
            reads: None,
        }
    }

    /// Generic constructor for cross-platform tests. Use this when
    /// constructing with non-iOS `Driver` / `DeviceControl` impls.
    /// Swap the device-control half, keeping the driver.
    ///
    /// Sense and act go through the runner on every device kind; what
    /// differs on a phone is the *device tooling* — `simctl` cannot see
    /// it, `devicectl` can. The default is the simulator control because
    /// that is what every constructor predates; a caller who knows the
    /// target is physical hands in the client that can actually reach it.
    #[must_use]
    pub fn with_device_control(mut self, device: Box<dyn DeviceControl>) -> Self {
        self.device = user_state::guarded(device);
        self
    }

    pub fn new_with(driver: Box<dyn smix_driver::Driver>, device: Box<dyn DeviceControl>) -> Self {
        App {
            driver,
            device: user_state::guarded(device),
            udid: None,
            ledger: IssuedLedger::new(),
            assert_screenshot_strict: None,
            launch_fresh_force_reinstall: None,
            lease: None,
            reads: None,
        }
    }

    /// Accessor for the underlying HTTP runner client, used by
    /// [`Session`] to drive the `/session/*` routes. Returns `None`
    /// when the driver is not backed by an HTTP runner (e.g. mock
    /// driver in tests).
    pub fn http_runner_client(&self) -> Option<&HttpRunnerClient> {
        self.driver.as_ios_driver().map(|ios| ios.runner())
    }

    /// Driver access gated on the iOS session precondition (v2 break #1).
    ///
    /// iOS driving must go through a live runner session: without one the
    /// request drops to the legacy per-request `resolveApp` + activate
    /// path the session model exists to remove, so a missing session is a
    /// named error, not a silent legacy fallback. Generalizes the
    /// per-verb precedent that `clear_app_data_with_launch` already
    /// carried onto every sense/act verb through this one chokepoint.
    ///
    /// iOS-only by construction: `http_runner_client()` is `Some` only for
    /// the iOS driver. Android serves no `/session/*` route and has no
    /// session concept — its `http_runner_client()` is `None`, so the
    /// guard passes through and Android drives sessionless as before.
    pub(crate) fn driving(&self) -> Result<&dyn smix_driver::Driver, ExpectationFailure> {
        if let Some(runner) = self.http_runner_client()
            && runner.session_id().is_none()
        {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "no session id on the client; run `smix run` (which \
                          auto-opens a session) or call `App::open_session` first"
                    .into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            }));
        }
        Ok(self.driver.as_ref())
    }

    /// Open a runner-side session bound to `bundle_id`.
    /// Subsequent requests via the returned [`Session`] send the
    /// `Session-Id` header and skip per-request activation entirely.
    ///
    /// `activate = true` causes the runner to `.activate()` the target
    /// once as part of the open (idiomatic when the target may not be
    /// foregrounded yet). `activate = false` opens a passive binding
    /// suitable when the caller has already ensured foreground state.
    ///
    /// This is the recommended surface for long-running gates. See the
    /// [`Session`] docs for the lifecycle contract.
    /// Take the device's lease for the life of this session.
    ///
    /// Returns what settling a previous holder's abandoned session
    /// produced, so the caller can report it rather than have it happen
    /// invisibly. Empty when the device was already free.
    ///
    /// Refuses, naming the holder, while somebody else's session is live.
    /// That refusal is the whole point: a `smix run` and a
    /// `smix sim uninstall` aimed at the same device used to proceed side
    /// by side, and whichever landed second won.
    ///
    /// # Errors
    ///
    /// [`leased::AdmissionError::InUse`] when another live session holds
    /// the device; [`leased::AdmissionError::NotSettled`] when a dead
    /// holder's leftovers could not be closed.
    pub fn hold_device_lease(
        &mut self,
        lease_dir: &smix_lease::store::LeaseDir,
        device_id: &str,
        executor: &dyn smix_lease::CleanupExecutor,
    ) -> Result<Vec<smix_lease::CleanupReport>, leased::AdmissionError> {
        // The guard lives only for the check. `Leased` borrows the
        // device control, which this struct owns, so keeping it would
        // make `App` self-referential; what outlives the block is the
        // receipt. Releasing is [`Self::release_device_lease`], not a
        // `Drop` on the guard — so ending the borrow here gives nothing
        // away.
        let (settled, adopted) = {
            let leased =
                leased::Leased::acquire(self.device.as_ref(), lease_dir, device_id, executor)?;
            (leased.settled().to_vec(), leased.adopted().clone())
        };
        self.lease = Some(LeaseHold {
            lease_dir: lease_dir.clone(),
            device_id: device_id.to_string(),
            adopted,
        });
        Ok(settled)
    }

    /// Whether this `App` currently holds a device lease.
    #[must_use]
    pub fn holds_device_lease(&self) -> bool {
        self.lease.is_some()
    }

    /// Give the device back.
    ///
    /// Idempotent, and safe to skip: an unreleased lease is not a leak,
    /// because the next process finds it, sees the holder is gone, and
    /// settles it. Releasing simply makes the device available sooner.
    ///
    /// A runner that was on the device before this took it stays, and stays
    /// recorded, also when its supervisor has restarted it since. An iOS
    /// runner that has ended is recorded no longer, unless its supervisor was
    /// recorded with it and still runs.
    ///
    /// # Errors
    ///
    /// Propagates a ledger write failure, which the caller should report
    /// rather than swallow — the device stays marked as held until it is
    /// fixed or this process exits.
    pub fn release_device_lease(&mut self) -> Result<(), smix_lease::store::LeaseError> {
        let Some(hold) = self.lease.take() else {
            return Ok(());
        };
        hold.adopted.give_back(&hold.lease_dir, &hold.device_id)
    }

    pub async fn open_session(
        mut self,
        bundle_id: &str,
        activate: bool,
    ) -> Result<Session, ExpectationFailure> {
        let state = self.open_session_inner(bundle_id, activate).await?;
        let session_id = self
            .http_runner_client()
            .and_then(|r| r.session_id())
            .map(str::to_string)
            .expect("open_session_inner set the session id on the client");
        Ok(Session {
            app: Some(self),
            session_id,
            state,
        })
    }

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

    async fn open_session_inner(
        &mut self,
        bundle_id: &str,
        activate: bool,
    ) -> Result<std::sync::Arc<std::sync::atomic::AtomicU8>, ExpectationFailure> {
        let runner = self.http_runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "open_session: driver has no HTTP runner client".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let req = smix_runner_client::SessionOpenRequest {
            bundle_id: bundle_id.to_string(),
            activate,
        };
        let resp = runner.open_session(&req).await.map_err(|e| {
            smix_driver::runner_call_failure(format!("open_session wire: {e}"), None, &e)
        })?;
        self.driver.set_session_id(Some(resp.session_id));
        // Hook the state atomic into the client so future
        // X-Sim-Health header transitions are visible to consumers via
        // Session::state(). Optimistic Healthy at open time.
        let state = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(
            SessionState::Healthy as u8,
        ));
        if let Some(runner) = self.http_runner_client() {
            runner.attach_session_state(state.clone());
        }
        Ok(state)
    }

    /// Refuse, or say what went unverified, before the first request.
    ///
    /// The check is host-side and happens BEFORE `ensure_reachable`, so
    /// a port pointing at somebody else's device is turned away before
    /// anything is sent to it. Ordering is the whole point: a guard
    /// that runs after the connection has already acted is a report,
    /// not a guard.
    fn check_port_owner(
        port: u16,
        named: Option<&str>,
        authority: &smix_driver::port_owner::Authority,
        platform: smix_driver::Platform,
    ) -> Result<(), ExpectationFailure> {
        use smix_driver::port_owner::Verdict;
        use smix_driver::{Platform, bring_up};
        let (decides, up) = match platform {
            Platform::Ios => ("The process on the port", bring_up::RUNNER_UP_IOS),
            Platform::Android => ("`adb forward --list`", bring_up::RUNNER_UP_ANDROID),
        };
        match smix_driver::port_owner::decide(port, named, authority) {
            Verdict::Proceed { unchecked, .. } => {
                if let Some(said) = unchecked {
                    eprintln!("warning: {said}");
                }
                Ok(())
            }
            Verdict::Refuse { reason } => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("refusing to drive port {port}: {reason}"),
                hint: Some(format!(
                    "{decides} decides which device a port reaches. Pass the \
                         --runner-port that belongs to the device you named, or bring one up \
                         with {up}."
                )),
                ..FailureInit::caused_by(smix_error::Cause::Host)
            })),
        }
    }

    /// Convenience: connect to a runner on `127.0.0.1:{port}` and probe
    /// `GET /health` once. Returns App ready for sense+act calls.
    pub async fn connect_to_runner(
        port: u16,
        named_device: Option<&str>,
    ) -> Result<Self, ExpectationFailure> {
        Self::check_port_owner(
            port,
            named_device,
            &smix_driver::port_owner::ask_ios(port),
            smix_driver::Platform::Ios,
        )?;
        let client = HttpRunnerClient::new(port);
        client.ensure_reachable().await.map_err(|e| {
            smix_driver::runner_call_failure(
                probe_said("runner", &e),
                Some(format!("check SmixRunner started on port {port}")),
                &e,
            )
        })?;
        Ok(App {
            driver: Box::new(SimctlDriver::new(client)),
            device: user_state::guarded(Box::new(IosDeviceControl::new())),
            udid: None,
            ledger: IssuedLedger::new(),
            assert_screenshot_strict: None,
            launch_fresh_force_reinstall: None,
            lease: None,
            reads: None,
        })
    }

    /// Like [`Self::connect_to_runner`] but WITHOUT the startup health
    /// probe: construction always succeeds, and a runner that is not up
    /// yet is reported by the first real call instead (every request
    /// path already tells the unreachable story with an actionable
    /// hint, and the client memoizes the probe).
    ///
    /// This exists for hosts whose own lifecycle starts before the
    /// runner's — the MCP server is launched by the MCP client at
    /// client startup, and dying there left a permanently dead server
    /// in every session where `smix runner up` came second.
    /// The port-ownership judgement rides along, deferred to the first
    /// real request. It cannot happen here: at MCP startup nobody holds
    /// the port yet, and answering then would refuse every session.
    #[must_use]
    pub fn connect_to_runner_lazy(port: u16, named_device: Option<&str>) -> Self {
        let client = HttpRunnerClient::new(port).with_port_owner_check(
            named_device.map(str::to_string),
            smix_driver::OwnerProbe::Ios.checker(),
        );
        App {
            driver: Box::new(SimctlDriver::new(client)),
            device: user_state::guarded(Box::new(IosDeviceControl::new())),
            udid: None,
            ledger: IssuedLedger::new(),
            assert_screenshot_strict: None,
            launch_fresh_force_reinstall: None,
            lease: None,
            reads: None,
        }
    }

    /// Connect to an Android Kotlin runner on `127.0.0.1:{port}`
    /// (the host-forwarded port that proxies to the device-side
    /// runner instrumentation). Returns App ready for cross-platform
    /// sense+act calls dispatched via AndroidDriver + AndroidDeviceControl.
    pub async fn connect_to_runner_android(
        port: u16,
        named_device: Option<&str>,
    ) -> Result<Self, ExpectationFailure> {
        use smix_driver::AndroidDriver;
        Self::check_port_owner(
            port,
            named_device,
            &smix_driver::port_owner::ask_android(port),
            smix_driver::Platform::Android,
        )?;
        let client = HttpRunnerClient::new(port);
        client.ensure_reachable().await.map_err(|e| {
            smix_driver::runner_call_failure(
                probe_said("Android runner", &e),
                Some(format!(
                    "check smix-android-runner instrument is up on port {port}"
                )),
                &e,
            )
        })?;
        Ok(App {
            driver: Box::new(AndroidDriver::new(client)),
            device: user_state::guarded(Box::new(AndroidDeviceControl::new())),
            udid: None,
            ledger: IssuedLedger::new(),
            assert_screenshot_strict: None,
            launch_fresh_force_reinstall: None,
            lease: None,
            reads: None,
        })
    }

    /// Bind a UDID for lifecycle operations (launch/terminate/install/etc.).
    pub fn with_udid<S: Into<String>>(mut self, udid: S) -> Self {
        self.udid = Some(udid.into());
        self
    }

    /// Thread the target bundle id down to the driver, which forwards
    /// it to the runner via the `App-Bundle-Id` HTTP header.
    ///
    /// The two platforms use it for different things. iOS rebinds
    /// `XCUIApplication(bundleIdentifier:)` per request, so calls stay
    /// pinned to the right app even when something else briefly claims
    /// foreground. Android has nothing to rebind — `/tree` walks every
    /// attached window — and uses the package to spell the
    /// `<pkg>:id/<tag>` resource ids that Compose emits on some
    /// layouts.
    #[must_use]
    pub fn with_bundle_id<S: Into<String>>(mut self, bundle: S) -> Self {
        let s: String = bundle.into();
        self.driver.set_target_bundle_id(&s);
        self
    }

    /// Enable auto-activate on every request. The iOS runner
    /// `.activate()`s the resolved target before operating. Costs one
    /// XCUITest activate call per request (~50-100ms); opt-in.
    ///
    /// **iOS only.** Android has no per-request activation to enable —
    /// foregrounding there is a `am start` shell command, which is what
    /// `open_session(.., activate: true)` and `foreground()` issue
    /// once, deliberately, rather than on every request.
    #[must_use]
    pub fn with_auto_activate(mut self, activate: bool) -> Self {
        self.driver.set_auto_activate(activate);
        self
    }

    /// Force key-event dispatch mode on text-input verbs. Sends
    /// `Input-Dispatch-Mode: key-events` header on every request.
    /// Covers the RN hidden-input pattern where a11y-focus lookup
    /// returns nothing. Also opt-in via `smix run --force-key-events`.
    #[must_use]
    pub fn with_force_key_events(mut self, force: bool) -> Self {
        self.driver.set_force_key_events(force);
        self
    }

    /// How taps wait for their target to stop moving. Also via
    /// `smix run --settle-max-ms` / `--settle-frames`.
    #[must_use]
    pub fn with_settle(mut self, settle: smix_driver::settle::Settle) -> Self {
        self.driver.set_settle(settle);
        self
    }

    /// End a wait for an element once the screen has been unchanged for
    /// `limit` without it. Also via `smix run --give-up-when-still-ms`.
    #[must_use]
    pub fn with_give_up_when_still(mut self, limit: Option<std::time::Duration>) -> Self {
        self.driver.set_give_up_when_still(limit);
        self
    }

    /// Inject the `assert_screenshot` strict-mode decision (v2 break #3).
    /// `Some(true)` = missing baseline is a `DriverError`; `Some(false)` =
    /// auto-record. `None` leaves the method on its
    /// `SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD` env fallback. `smix run`
    /// always injects `Some(resolved)` from `.smix/config.yaml`.
    #[must_use]
    pub fn with_assert_screenshot_strict(mut self, strict: Option<bool>) -> Self {
        self.assert_screenshot_strict = strict;
        self
    }

    /// Inject the `launch_fresh` force-reinstall decision (v2 break #3).
    /// `Some(true)` = uninstall+install path; `Some(false)` = in-place
    /// clear. `None` leaves the method on its
    /// `SMIX_LAUNCH_FRESH_FORCE_REINSTALL` env fallback. `smix run` always
    /// injects `Some(resolved)` from `.smix/config.yaml`.
    #[must_use]
    pub fn with_launch_fresh_force_reinstall(mut self, force: Option<bool>) -> Self {
        self.launch_fresh_force_reinstall = force;
        self
    }

    pub fn udid(&self) -> Option<&str> {
        self.udid.as_deref()
    }

    /// Direct access to underlying `Driver` trait object.
    /// Use `app.driver()` for cross-platform calls; downcast to
    /// `IosDriver` only if iOS-specific behavior needed.
    pub fn driver(&self) -> &dyn smix_driver::Driver {
        self.driver.as_ref()
    }

    /// Access simctl when this app is controlled by an Apple simulator.
    /// Physical devices and Android targets expose their own device controls.
    pub fn simctl(&self) -> Option<&SimctlClient> {
        self.device.as_ios_simctl()
    }

    /// Cross-platform sim/host control trait object.
    pub fn device(&self) -> &dyn DeviceControl {
        self.device.as_ref()
    }

    pub(crate) fn require_udid(&self) -> Result<&str, ExpectationFailure> {
        self.udid.as_deref().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "App not bound to a UDID; use .with_udid(...) first".into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })
    }
}

/// What a failed `/health` probe is said as: only a runner that never
/// answered is unreachable, and one that answered with an error is said in
/// the error's own words.
fn probe_said(runner: &str, e: &smix_driver::RunnerTransportError) -> String {
    if smix_driver::no_runner_answered(e) {
        format!("{runner} unreachable: {e}")
    } else {
        e.to_string()
    }
}

#[cfg(test)]
mod port_owner_tests;

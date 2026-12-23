use crate::*;

impl App {
    pub async fn screenshot(&self) -> Result<Vec<u8>, ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .screenshot(udid)
            .await
            .map_err(simctl_to_failure)
    }

    /// Capture a frame preferring the fast raw-BGRA path (skips PNG
    /// encode+decode for diff-loop consumers). Falls back to a PNG frame when
    /// the direct IOSurface path is unavailable. See
    /// [`DeviceControl::capture_bgra`].
    ///
    /// On a physical iPhone or iPad the frame is a PNG taken by the runner
    /// on the device: surface capture is a CoreSimulator facility, and the
    /// phone's device control refuses it.
    ///
    /// Since smix 2.0.0.
    pub async fn capture_bgra(
        &self,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, ExpectationFailure> {
        let udid = self.require_udid()?;
        if self.is_physical_apple() {
            return self.runner_frame().await;
        }
        self.device
            .capture_bgra(udid)
            .await
            .map_err(simctl_to_failure)
    }

    /// One frame from the runner's own screenshot route, the hand that
    /// drives the device.
    async fn runner_frame(
        &self,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, ExpectationFailure> {
        let runner = self.driving()?.runner_client().ok_or_else(|| {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "capture: a frame of a physical device comes from its runner, \
                          and this driver has no runner"
                    .into(),
                ..FailureInit::caused_by(smix_error::Cause::Flow)
            })
        })?;
        let png = runner.screenshot().await.map_err(|e| {
            if screenshot_route_absent(&e) {
                return ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "capture: a frame of a physical device comes from its runner, \
                         and the runner answered `{e}`. That runner predates the /screenshot route."
                    ),
                    hint: Some(format!(
                        "bring up the runner this smix ships: {}, with `--team <TEAM>` when \
                         several teams could sign, and `--runner-bundle-prefix <PREFIX>` when \
                         the runner was signed under one",
                        smix_driver::bring_up::REPLACE_RUNNER_IOS
                    )),
                    ..FailureInit::caused_by(smix_driver::transport_cause(&e))
                });
            }
            smix_driver::transport_to_failure(e)
        })?;
        Ok(smix_simctl::surface_capture::CapturedFrame::Png(png))
    }

    /// Register a fixture-side action anchor in the SDK ledger so that
    /// the `capsule_reconcile` window can attribute the
    /// `kAXFirstResponderChangedNotification` (1018) the fixture's
    /// UIKit modal present is about to emit. Use this immediately
    /// before triggering a fixture-owned present path
    /// (UIActivityViewController, UIDocumentPickerViewController,
    /// SpringBoard system popup) that `smix-driver` would otherwise
    /// leave unattributed — without it, the phantom focus change
    /// inflates `unattributed_count`.
    pub fn mark_fixture_action(&self, action_id: &str) {
        self.ledger
            .record_fixture_action(now_ms(), action_id.to_string());
    }

    /// What the issued-action ledger holds now, oldest first.
    #[doc(hidden)]
    pub fn issued_actions(&self) -> Vec<IssuedAction> {
        self.ledger.get_all()
    }

    // ---- sense (driver-bound) -----------------------------------------

    /// How many of the tree's units make one device-independent point:
    /// 1 on iOS, whose tree is in points; the display's density on
    /// Android, whose readers report physical pixels.
    pub async fn pixels_per_point(&self) -> Result<f64, ExpectationFailure> {
        self.driver().pixels_per_point().await
    }

    pub async fn tree(&self) -> Result<A11yNode, ExpectationFailure> {
        self.driving()?.tree(None).await
    }

    pub async fn describe(&self) -> Result<ScreenDescription, ExpectationFailure> {
        // describe() is App-layer aggregation (not on the Driver trait
        // per cross-platform design). Inlined: driver.tree() +
        // collect_visible_summaries.
        let tree = self.driving()?.tree(None).await?;
        Ok(ScreenDescription {
            screenshot: None,
            elements: collect_visible_summaries(&tree, smix_screen::DEFAULT_VISIBLE_LIMIT),
            // Same two sources as the driver's describe(). Two
            // constructors for one aggregate is how the fields drifted
            // to empty here while nobody noticed.
            front_app: smix_driver::front_app_of(&tree),
            summary: String::new(),
            captured_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as f64)
                .unwrap_or(0.0),
            unread: smix_screen::unread_note(&tree),
        })
    }

    /// The node `selector` names now, `None` when it is not on a screen
    /// that was read. A screen without the app, such as an Android tree
    /// read just after a launch that holds the status bar alone, is looked
    /// at again for up to 3 s; a read screen is one look.
    ///
    /// # Errors
    /// `SCREEN_NOT_READ` when no look in that time read the app's screen.
    pub async fn find_one(
        &self,
        selector: &Selector,
    ) -> Result<Option<A11yNode>, ExpectationFailure> {
        smix_driver::absence::found_now(self.driving()?, selector).await
    }

    /// Every node `selector` names now, about a screen that was read, as
    /// [`Self::find_one`].
    ///
    /// # Errors
    /// As [`Self::find_one`].
    pub async fn find_all(&self, selector: &Selector) -> Result<Vec<A11yNode>, ExpectationFailure> {
        let driver = self.driving()?;
        smix_driver::absence::answer_now(
            driver,
            selector,
            |tree| {
                Ok(smix_selector_resolver::resolve_selector_all(tree, selector)
                    .into_iter()
                    .cloned()
                    .collect())
            },
            || driver.find_all(selector, None),
        )
        .await
    }

    /// Whether `selector` is on screen now, about a screen that was read,
    /// as [`Self::find_one`]. A loop that looks again on its own asks
    /// [`Self::look`], which answers each look as it came.
    ///
    /// # Errors
    /// As [`Self::find_one`].
    pub async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        let driver = self.driving()?;
        smix_driver::absence::answer_now(
            driver,
            selector,
            |tree| Ok(smix_selector_resolver::resolve_selector(tree, selector).is_some()),
            || driver.find(selector, None),
        )
        .await
    }

    /// One look for `selector`, saying whether the screen it read held the
    /// app: what every check that something is absent is built on.
    pub async fn look(
        &self,
        selector: &Selector,
    ) -> Result<smix_driver::absence::Look, ExpectationFailure> {
        self.driving()?.look(selector).await
    }

    pub async fn system_popups(&self) -> Result<Vec<SystemPopup>, ExpectationFailure> {
        self.driving()?.system_popups(None).await
    }

    /// Tap a button on a previously enumerated system popup. `popup_id`
    /// and `button_id` round-trip from `system_popups()` — the runner
    /// walks the same scan order so callers don't need to manage an id
    /// map. Returns `Ok(true)` when matched and tapped, `Ok(false)` when
    /// the runner returned 404 not_found (popup or button id stale).
    /// Paired with `system_popups()` to close the sense/act loop on
    /// iOS system popups.
    pub async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        // Anchor the popup-action tap in the SDK ledger so any
        // kAXFirstResponderChangedNotification 1018 the SpringBoard alert
        // dismissal emits attributes to this action (was previously
        // unattributed because system_popup_action skipped record_tap).
        self.ledger.record_tap(
            now_ms(),
            Some(format!(
                "system_popup_action(popup={popup_id} btn={button_id})"
            )),
        );
        self.driving()?
            .system_popup_action(popup_id, button_id)
            .await
    }
}

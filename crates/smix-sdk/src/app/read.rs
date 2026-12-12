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
    /// Since smix 2.0.0.
    pub async fn capture_bgra(
        &self,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, ExpectationFailure> {
        let udid = self.require_udid()?;
        self.device
            .capture_bgra(udid)
            .await
            .map_err(simctl_to_failure)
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
        })
    }

    pub async fn find_one(
        &self,
        selector: &Selector,
    ) -> Result<Option<A11yNode>, ExpectationFailure> {
        self.driving()?.find_one(selector, None).await
    }

    pub async fn find_all(&self, selector: &Selector) -> Result<Vec<A11yNode>, ExpectationFailure> {
        self.driving()?.find_all(selector, None).await
    }

    pub async fn find(&self, selector: &Selector) -> Result<bool, ExpectationFailure> {
        self.driving()?.find(selector, None).await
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

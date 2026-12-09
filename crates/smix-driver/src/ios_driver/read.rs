use crate::absent_route::Refused;
use crate::*;

impl IosDriver {
    pub fn new(runner: HttpRunnerClient) -> Self {
        IosDriver {
            runner,
            settle: settle::Settle::default(),
            give_up_when_still: None,
            host_keys: std::sync::Arc::new(crate::ios_driver::keys::SimulatorKeys),
            no_keyboard_state: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Press a simulator's hardware keys through `keys` instead of
    /// SimulatorKit: for a caller that has no simulator to press them on.
    #[must_use]
    pub fn with_host_keys(mut self, keys: std::sync::Arc<dyn HostKeys>) -> Self {
        self.host_keys = keys;
        self
    }

    pub fn runner(&self) -> &HttpRunnerClient {
        &self.runner
    }

    /// Mutable accessor for the wrapped client. Used by the
    /// Driver-trait pass-through (`set_target_bundle_id` /
    /// `set_auto_activate`) so the client's per-request context can be
    /// mutated after driver construction.
    pub fn runner_mut(&mut self) -> &mut HttpRunnerClient {
        &mut self.runner
    }

    /// Set the target bundle id sent to the runner on every request.
    /// Threads `--app` from the CLI down to the wire so the
    /// runner's per-request rebind logic can resolve to the right
    /// XCUIApplication.
    #[must_use]
    pub fn with_target_bundle_id<S: Into<String>>(mut self, bundle: S) -> Self {
        self.runner = self.runner.with_target_bundle_id(bundle);
        self
    }

    /// Enable `App-Activate: true` on every request. Forces the runner
    /// to call `.activate()` on the resolved target before each
    /// operation. Wired from `smix run --activate`.
    #[must_use]
    pub fn with_auto_activate(mut self, activate: bool) -> Self {
        self.runner = self.runner.with_auto_activate(activate);
        self
    }

    // ---- sense ---------------------------------------------------------

    /// Fetch full a11y tree (passthru to `GET /tree`).
    pub async fn tree(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        let tree = self.runner.get_tree(include).await;
        self.told(tree).await.map(|t| t.root)
    }

    /// Aggregate `ScreenDescription` (DFS visible summaries; no
    /// screenshot here — caller adds when needed).
    pub async fn describe(&self) -> Result<ScreenDescription, ExpectationFailure> {
        let tree = self.tree(None).await?;
        Ok(ScreenDescription {
            screenshot: None,
            elements: collect_visible_summaries(&tree, DEFAULT_VISIBLE_LIMIT),
            front_app: front_app_of(&tree),
            // `summary` stays empty by contract: the field docs say the
            // caller writes it, and there is no single honest source
            // for it here. The other two used to be empty for no
            // reason at all.
            summary: String::new(),
            captured_at: captured_at_unix_millis(),
        })
    }

    /// Resolve selector → single node (passthru-ish: driver.tree + resolver).
    pub async fn find_one(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Option<A11yNode>, ExpectationFailure> {
        let tree = self.tree_with_retry(include).await?;
        Ok(resolve_selector(&tree, selector).cloned())
    }

    /// Resolve selector → its centroid as viewport-normalized
    /// `(nx, ny)` in `[0, 1]`. `None` when selector resolves no node OR
    /// the matched node has an empty / offscreen frame. Used by adapter
    /// AnchorRelative dispatch to find an anchor's center before adding
    /// a `(dx, dy)` shift.
    pub async fn find_norm_coord(
        &self,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure> {
        let tree = self.tree_with_retry(None).await?;
        match resolve_to_norm_coord(&tree, selector) {
            Ok((nx, ny)) => Ok(Some((nx, ny))),
            Err(HostResolveError::NotFound | HostResolveError::EmptyMatchedFrame) => Ok(None),
            Err(HostResolveError::UnknownAppFrame) => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "find_norm_coord: tree bounds w/h ≤ 0 (unknown app frame)".into(),
                ..Default::default()
            })),
            Err(HostResolveError::CentroidOutOfFrame { .. }) => Ok(None),
        }
    }

    /// Resolve selector → all matching nodes.
    pub async fn find_all(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<Vec<A11yNode>, ExpectationFailure> {
        let tree = self.tree_with_retry(include).await?;
        Ok(resolve_selector_all(&tree, selector)
            .into_iter()
            .cloned()
            .collect())
    }

    /// Boolean existence quick-probe.
    ///
    /// Selector-type dispatch:
    /// - Text selectors with no spatial / index modifiers → runner
    ///   `/find` route (Apple element query, no full-tree snapshot —
    ///   the fast path).
    /// - Id / Label / Role / Focused / Anchor selectors, and Text
    ///   with spatial (`below` / `near` / ...) or index (`nth` /
    ///   `first` / `last`) modifiers → host-resolve fallback:
    ///   `tree() + resolve_selector_all()` client-side. The runner
    ///   `/find` route only knows how to query by text predicate, so
    ///   anything richer has to ride on the full tree snapshot.
    ///
    /// Both dispatch branches poll within `TOTAL_TIMEOUT_MS` on
    /// `/find` 500 or `/tree` 500 (sim still launching, runner
    /// re-attach, etc.), matching the `wait_for` transient-retry
    /// pattern.
    pub async fn find(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, ExpectationFailure> {
        if can_use_find_route(selector) {
            let start = Instant::now();
            let timeout = Duration::from_millis(TOTAL_TIMEOUT_MS);
            let mut last_transport_err: Option<ExpectationFailure> = None;
            loop {
                // The live route asks for on-screen (frame ∩
                // app frame), not bare existence. Bare `.exists` is
                // true for below-the-fold elements, which made `find`
                // (and everything built on it: runFlow.when gates,
                // wait_for_not_visible, tapOn poll probes) disagree
                // with tapOn's honest resolution on scrollable screens.
                match self.runner.find_on_screen(selector, include).await {
                    Ok(present) => return Ok(present),
                    Err(e) => match self.refused(e).await {
                        Refused::NoRoute(failure) => return Err(failure),
                        Refused::Otherwise(failure) => {
                            if start.elapsed() >= timeout {
                                return Err(last_transport_err.unwrap_or(failure));
                            }
                            last_transport_err = Some(failure);
                        }
                    },
                }
                sleep(poll::pause_after(start.elapsed())).await;
            }
        } else {
            let tree = self.tree_with_retry(include).await?;
            // Tree-resolve branch gains the same live
            // on-screen confirmation as wait_for. See
            // `confirm_on_screen` for semantics.
            let matched = resolve_selector_all(&tree, selector);
            if matched.is_empty() {
                return Ok(false);
            }
            Ok(self.confirm_on_screen(&matched, include).await?)
        }
    }

    /// Live on-screen confirmation for tree-matched nodes.
    ///
    /// iOS 26.5 + RN 0.86 Fabric SNAPSHOT frames drift for
    /// below-the-fold elements: the tree reports stale in-viewport
    /// coords with `visible=true`, so the resolver's frame∩viewport
    /// filter passes while the element is actually off screen. The
    /// LIVE XCUI query re-resolves current layout and tells the
    /// truth (the same reason `tapOn` fails honestly on such
    /// elements).
    ///
    /// For up to the first 3 matched nodes that carry a
    /// live-queryable handle (`identifier`, else `label` — the two
    /// fields the runner `/find` predicate matches), ask the runner
    /// whether an element with that handle is on screen right now.
    /// Any confirmed node ⇒ true. Nodes with NO handle can't be
    /// live-confirmed — if none of the matched nodes has a handle,
    /// the tree verdict stands; OCR tiers remain the fallback for
    /// handle-less degraded trees.
    ///
    /// A runner that has no live route (an older build answering 404
    /// with no `not_found` in the body) lets the tree verdict stand —
    /// it cannot be asked. Any other failure to ask is an error under
    /// its own code: this probe exists because tree frames go stale,
    /// and answering "could not confirm" with "confirmed on screen"
    /// turned a sick runner into a positive verdict. The failure says
    /// whether asking again can end otherwise, for a caller that polls.
    pub(crate) async fn confirm_on_screen(
        &self,
        matched: &[&A11yNode],
        include: Option<IncludeScope>,
    ) -> Result<bool, Refused> {
        let mut had_handle = false;
        for node in matched.iter().take(3) {
            let handle = node
                .identifier
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| node.label.as_deref().filter(|s| !s.is_empty()));
            let Some(handle) = handle else { continue };
            had_handle = true;
            let probe = Selector::Text {
                text: Pattern::Text(handle.to_string()),
                modifiers: smix_selector::Modifiers::default(),
            };
            match self.runner.find_on_screen(&probe, include).await {
                Ok(true) => return Ok(true),
                Ok(false) => continue,
                Err(RunnerTransportError::NonSuccessStatus {
                    status: 404, body, ..
                }) if !body.contains("\"not_found\"") => {
                    return Ok(true);
                }
                Err(e) => match self.refused(e).await {
                    Refused::Otherwise(failure) if failure.code.judges_the_screen() => continue,
                    refused => return Err(refused),
                },
            }
        }
        // No node carried a live handle → cannot confirm → trust tree.
        Ok(!had_handle)
    }

    /// `/tree`, with transport errors retried within `TOTAL_TIMEOUT_MS`
    /// and only the last one surfaced — the transport half of `wait_for`'s
    /// loop, for `find_one` / `find_all` / `find`.
    pub(crate) async fn tree_with_retry(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<A11yNode, ExpectationFailure> {
        self.perceived_with_retry(include).await.map(|t| t.root)
    }

    /// [`Self::tree_with_retry`], keeping which reader the tree came from.
    pub(crate) async fn perceived_with_retry(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<smix_runner_client::PerceivedTree, ExpectationFailure> {
        let start = Instant::now();
        let timeout = Duration::from_millis(TOTAL_TIMEOUT_MS);
        let mut last_transport_err: Option<ExpectationFailure> = None;
        let mut in_background = app_away::Away::default();
        loop {
            let e = match self.runner.get_tree(include).await {
                Ok(tree) => return Ok(tree),
                Err(e) => self.refused(e).await,
            };
            match e {
                Refused::NoRoute(e) => return Err(e),
                Refused::Otherwise(e) => {
                    if in_background.gives_up(&e) {
                        return Err(e);
                    }
                    if start.elapsed() >= timeout {
                        return Err(last_transport_err.unwrap_or(e));
                    }
                    last_transport_err = Some(e);
                }
            }
            sleep(poll::pause_after(start.elapsed())).await;
        }
    }

    /// `GET /system-popups` passthru.
    pub async fn system_popups(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<Vec<SystemPopup>, ExpectationFailure> {
        self.told(self.runner.system_popups(include).await).await
    }

    /// `POST /system-popup-action` passthru.
    /// Returns `Ok(true)` when the runner matched and tapped, `Ok(false)`
    /// on 404 not_found. Transport errors map to `ExpectationFailure`.
    pub async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, ExpectationFailure> {
        self.told(self.runner.system_popup_action(popup_id, button_id).await)
            .await
    }
}

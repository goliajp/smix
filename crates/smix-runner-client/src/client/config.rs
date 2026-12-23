use crate::*;

impl HttpRunnerClient {
    /// Construct a client targeting `http://127.0.0.1:{port}`.
    pub fn new(port: u16) -> Self {
        Self::with_base(format!("http://127.0.0.1:{port}"))
    }

    /// Judge, on the first request, whether this port reaches the named
    /// device.
    ///
    /// Deferred rather than done here because the lazy construction path
    /// exists for hosts that start before any runner does: at that
    /// moment nobody holds the port, and judging it would refuse every
    /// startup.
    #[must_use]
    pub fn with_port_owner_check(mut self, device: Option<String>, probe: PortOwnerCheck) -> Self {
        self.expected_device = device;
        self.owner_probe = Some(probe);
        self.port_verdict = tokio::sync::OnceCell::new();
        self
    }

    /// Ask `check` before every request, each try of one that is sent again
    /// included, and send none it answers with an error.
    #[must_use]
    pub fn with_reach_check(mut self, check: ReachCheck) -> Self {
        self.may_reach = MayReach(Some(check));
        self
    }

    /// Construct with an explicit base URL (test / non-localhost cases).
    pub fn with_base<S: Into<String>>(base: S) -> Self {
        // No pooled connections. The iOS runner's server keeps an HTTP/1.1
        // connection open until the client ends it; a pooled connection could
        // have the next action written onto it as the server gave it up, and
        // that action never arrives. So every connection carries one request
        // and the client ends it after the answer. A loopback connect costs
        // well under a millisecond.
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .pool_max_idle_per_host(0)
            .build()
            .expect("reqwest::Client::builder default never fails");
        HttpRunnerClient {
            base: base.into(),
            client,
            reachable: Arc::new(AtomicBool::new(false)),
            answered: Arc::new(AtomicBool::new(false)),
            target_bundle_id: None,
            auto_activate: false,
            input_dispatch_mode: None,
            session_id: None,
            expected_device: None,
            owner_probe: None,
            port_verdict: tokio::sync::OnceCell::new(),
            may_reach: MayReach(None),
            aim_checks: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            liveness: Arc::new(std::sync::Mutex::new(None)),
            sim_health: None,
            session_state: Arc::new(std::sync::Mutex::new(None)),
            probe_seen: Arc::new(std::sync::Mutex::new(None)),
            probe_touch_areas: false,
            webview_bridge_port: webview_bridge_port_from(
                std::env::var("SMIX_WEBVIEW_BRIDGE_PORT").ok().as_deref(),
            ),
        }
    }

    /// Point `webview_eval` at a different in-app bridge port.
    #[must_use]
    pub fn with_webview_bridge_port(mut self, port: u16) -> Self {
        self.webview_bridge_port = port;
        self
    }

    /// Attach the SDK Session's state atomic so the
    /// client updates it on every response by parsing `X-Sim-Health`.
    /// Called by `App::open_session`. External callers rarely need
    /// this directly.
    pub fn attach_session_state(&self, state: Arc<std::sync::atomic::AtomicU8>) {
        let mut guard = self
            .session_state
            .lock()
            .expect("session_state mutex must not be poisoned");
        *guard = Some(state);
    }

    /// What this runner has said it checks itself before a touch.
    pub fn aim_checks(&self) -> AimChecks {
        AimChecks::from_bits(self.aim_checks.load(Ordering::Relaxed))
    }

    pub(crate) fn store_session_state(&self, state: u8) {
        let guard = self
            .session_state
            .lock()
            .expect("session_state mutex must not be poisoned");
        if let Some(atomic) = guard.as_ref() {
            atomic.store(state, std::sync::atomic::Ordering::Release);
        }
    }

    /// Set the target bundle id sent as `App-Bundle-Id` header on
    /// every subsequent request. Runner rebinds
    /// `XCUIApplication(bundleIdentifier:)` per request if this differs
    /// from its boot-time default.
    #[must_use]
    pub fn with_target_bundle_id<S: Into<String>>(mut self, bundle: S) -> Self {
        self.target_bundle_id = Some(bundle.into());
        self
    }

    /// Mutable variant of [`Self::with_target_bundle_id`]. Used from
    /// the driver-trait pass-through where the driver holds the client
    /// by value and can't easily use the builder shape.
    pub fn set_target_bundle_id<S: Into<String>>(&mut self, bundle: S) {
        self.target_bundle_id = Some(bundle.into());
    }

    /// When set, every subsequent request sends `App-Activate: true`,
    /// causing the runner to `.activate()` the resolved target before
    /// operating.
    #[must_use]
    pub fn with_auto_activate(mut self, activate: bool) -> Self {
        self.auto_activate = activate;
        self
    }

    /// Report where a `TouchDelegate` sends touches in the probe's tree
    /// as well as the accessibility one (`touchBounds`).
    #[must_use]
    pub fn with_probe_touch_areas(mut self, on: bool) -> Self {
        self.probe_touch_areas = on;
        self
    }

    /// Mutable variant of [`Self::with_auto_activate`].
    pub fn set_auto_activate(&mut self, activate: bool) {
        self.auto_activate = activate;
    }

    /// Set the input dispatch mode header.
    /// Sent as `Input-Dispatch-Mode: <mode>` on every request; the routes
    /// that type read it (`/fill`, `/clear` and `/input-text` on iOS,
    /// `/input-text` on Android):
    /// - `a11y` (default) — iOS types only once it saw the focus in the
    ///   target; with no target, `/fill` first needs a focused element or a
    ///   keyboard; Android types with `input text`, or sets text `input text`
    ///   cannot type on the field
    /// - `key-events` — the characters go only as key events: iOS looks for
    ///   the focus in a target once and sends the keys even when it is not
    ///   there, answering unread, and with no target types into the focus
    ///   without asking the tree for evidence of it; Android never sets the
    ///   typed text on the field and refuses with 400, entering nothing,
    ///   text it would have had to set
    ///
    /// Neither mode changes which field is looked for: a named field is
    /// looked for first and a miss types nothing. `--force-key-events` on
    /// `smix run` sets this to `key-events`.
    #[must_use]
    pub fn with_input_dispatch_mode(mut self, mode: InputDispatchMode) -> Self {
        self.input_dispatch_mode = Some(mode);
        self
    }

    /// Mutable variant.
    pub fn set_input_dispatch_mode(&mut self, mode: InputDispatchMode) {
        self.input_dispatch_mode = Some(mode);
    }

    /// Back to sending no `Input-Dispatch-Mode`.
    pub fn clear_input_dispatch_mode(&mut self) {
        self.input_dispatch_mode = None;
    }

    /// The input dispatch mode set on this client; `None` sends no header.
    #[must_use]
    pub fn input_dispatch_mode(&self) -> Option<InputDispatchMode> {
        self.input_dispatch_mode
    }

    /// Accessor for the current target bundle. Used by callers
    /// that want to log or diagnose.
    pub fn target_bundle_id(&self) -> Option<&str> {
        self.target_bundle_id.as_deref()
    }

    /// Accessor for the current auto-activate flag.
    pub fn auto_activate(&self) -> bool {
        self.auto_activate
    }

    /// Attach a session id sent as the `Session-Id` header on every
    /// subsequent request. When the runner sees this header it looks up
    /// the session's cached `XCUIApplication` and skips the per-request
    /// `.activate()`, eliminating the activation storm on long-running
    /// gates. Typically not called directly — use `open_session()` +
    /// a session wrapper instead.
    pub fn set_session_id<S: Into<String>>(&mut self, id: S) {
        self.session_id = Some(id.into());
    }

    /// Clear a previously-set session id, reverting to legacy per-request
    /// `resolveApp()` (now itself rate-limited to at most one `.activate()`
    /// per 5 s per bundle-id).
    pub fn clear_session_id(&mut self) {
        self.session_id = None;
    }

    /// The session id in force for outgoing requests, or `None` if the
    /// legacy per-request rebind path is in use.
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// Enable liveness observability. The client tracks the last `window`
    /// request outcomes; if a majority are non-success (5xx, unreachable,
    /// connection-refused), subsequent calls surface
    /// [`RunnerTransportError::RunnerDegraded`] instead of returning
    /// silent stale data. On any `is_connect()` failure the client also
    /// probes `/health`; if that fails within 1 s the next call surfaces
    /// [`RunnerTransportError::RunnerDied`].
    ///
    /// Idempotent; safe to call more than once (last window size wins).
    /// Disabled by default.
    #[must_use]
    pub fn with_liveness_window(self, window: usize) -> Self {
        {
            let mut guard = self
                .liveness
                .lock()
                .expect("liveness mutex must not be poisoned");
            *guard = Some(LivenessState::with_window(window));
        }
        self
    }

    /// Attach a [`smix_sim_health::SimHealthMonitor`] that receives
    /// `/health` outcome observations. Every `health()`, `health_detail()`
    /// and internal `probe_death()` call feeds
    /// `SimHealthMonitor::record_health_ok` / `record_health_fail`, and
    /// subscribers get a `Degraded` / `Dead` transition without polling.
    ///
    /// Additive over `with_liveness_window`; both may be enabled at the
    /// same time — the liveness window handles per-call transport
    /// classification, the sim-health monitor aggregates across the
    /// wider observation surface (screenshot wall time, watched
    /// processes) fed by other crates.
    ///
    /// Since smix 1.0.4.
    #[must_use]
    pub fn with_sim_health(mut self, monitor: smix_sim_health::SimHealthMonitor) -> Self {
        self.sim_health = Some(monitor);
        self
    }

    /// Mutable variant of [`Self::with_sim_health`].
    pub fn set_sim_health(&mut self, monitor: smix_sim_health::SimHealthMonitor) {
        self.sim_health = Some(monitor);
    }

    /// Accessor for the attached sim-health monitor, or `None` if the
    /// caller opted out. Used by driver / SDK layers that need to
    /// subscribe to state transitions or read the current classification.
    pub fn sim_health(&self) -> Option<&smix_sim_health::SimHealthMonitor> {
        self.sim_health.as_ref()
    }

    /// Apply per-request context headers to a reqwest builder.
    /// Every method that constructs a request calls this so the
    /// `App-Bundle-Id` / `App-Activate` / `Session-Id` /
    /// `Input-Dispatch-Mode` headers are sent uniformly.
    pub(crate) fn apply_context(
        &self,
        builder: reqwest::RequestBuilder,
    ) -> reqwest::RequestBuilder {
        self.apply_context_in(self.input_dispatch_mode, builder)
    }

    /// [`Self::apply_context`] with the dispatch mode of this one request.
    pub(crate) fn apply_context_in(
        &self,
        mode: Option<InputDispatchMode>,
        builder: reqwest::RequestBuilder,
    ) -> reqwest::RequestBuilder {
        let mut b = builder;
        if let Some(bundle) = &self.target_bundle_id {
            b = b.header("App-Bundle-Id", bundle);
        }
        if self.auto_activate {
            b = b.header("App-Activate", "true");
        }
        if let Some(mode) = mode {
            b = b.header("Input-Dispatch-Mode", mode.header_value());
        }
        if let Some(sid) = &self.session_id {
            b = b.header("Session-Id", sid);
        }
        b
    }

    /// Base URL accessor.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The port of [`Self::base`], when it names one.
    pub fn port(&self) -> Option<u16> {
        self.base
            .rsplit_once(':')?
            .1
            .trim_end_matches('/')
            .parse()
            .ok()
    }

    // ---- low-level helpers ----

    pub(crate) fn url(&self, endpoint: &str, include: Option<IncludeScope>) -> String {
        match include {
            Some(s) => {
                // An endpoint may carry a query of its own (`/tree?hollow=`),
                // and a second `?` would fold `include` into its value.
                let join = if endpoint.contains('?') { '&' } else { '?' };
                format!("{}{}{join}include={}", self.base, endpoint, s.query_value())
            }
            None => format!("{}{}", self.base, endpoint),
        }
    }
}

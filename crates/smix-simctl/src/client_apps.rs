use super::*;

impl SimctlClient {
    /// Construct a new client with default screenshot pacing (100 ms
    /// interval floor, adaptive slow-path lift to 1500 ms, circuit
    /// breaker on ≥ 1500 ms walls or failures).
    pub fn new() -> Self {
        SimctlClient {
            screenshot_pacer: Arc::new(std::sync::Mutex::new(ScreenshotPacer::new(
                ScreenshotPacerConfig::default(),
            ))),
            capture_hosts: Arc::new(tokio::sync::Mutex::new(
                surface_capture::CaptureHostRegistry::default(),
            )),
            one_screen: Arc::default(),
        }
    }

    /// Override the screenshot pacer with a custom config.
    ///
    /// Since smix 1.0.4.
    #[must_use]
    pub fn with_screenshot_pacer(self, config: ScreenshotPacerConfig) -> Self {
        {
            let mut guard = self
                .screenshot_pacer
                .lock()
                .expect("screenshot pacer mutex must not be poisoned");
            *guard = ScreenshotPacer::new(config);
        }
        self
    }

    /// Attach a [`smix_sim_health::SimHealthMonitor`] to receive
    /// screenshot wall-time observations from every `screenshot`
    /// call. Composes with the pacer — the pacer still enforces its
    /// interval / circuit locally, and the monitor sees the same
    /// walls for global state classification.
    ///
    /// Since smix 1.0.4.
    #[must_use]
    pub fn with_sim_health(self, monitor: smix_sim_health::SimHealthMonitor) -> Self {
        {
            let mut guard = self
                .screenshot_pacer
                .lock()
                .expect("screenshot pacer mutex must not be poisoned");
            guard.set_monitor(monitor);
        }
        self
    }

    // ---- inventory ------------------------------------------------------

    /// `xcrun simctl list runtimes -j` → `Vec<SimctlRuntime>`.
    pub async fn list_runtimes(&self) -> Result<Vec<SimctlRuntime>, DeviceControlError> {
        let raw = simctl_run(&["list", "runtimes", "-j"]).await?;
        #[derive(Deserialize)]
        struct Wrap {
            runtimes: Vec<RawRuntime>,
        }
        #[derive(Deserialize)]
        struct RawRuntime {
            identifier: String,
            name: String,
            version: String,
            #[serde(rename = "isAvailable", default)]
            is_available: bool,
        }
        let w: Wrap = serde_json::from_str(&raw).map_err(|e| DeviceControlError::Malformed {
            subcommand: "list runtimes".into(),
            detail: e.to_string(),
        })?;
        Ok(w.runtimes
            .into_iter()
            .map(|r| SimctlRuntime {
                identifier: r.identifier,
                name: r.name,
                version: r.version,
                is_available: r.is_available,
            })
            .collect())
    }

    /// `xcrun simctl list devices -j` → flattened `Vec<SimctlDevice>`.
    pub async fn list_devices(&self) -> Result<Vec<SimctlDevice>, DeviceControlError> {
        devices::parse(&simctl_run(&["list", "devices", "-j"]).await?)
    }

    // ---- lifecycle ------------------------------------------------------

    /// `xcrun simctl shutdown <udid>`.
    pub async fn shutdown(&self, udid: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["shutdown", udid]).await?;
        Ok(())
    }

    /// `defaults <args…>` inside the simulator, with the first spelling in
    /// [`DEFAULTS_PROGRAMS`] that starts. Any answer from `defaults`
    /// itself — including a refusal — is returned as it came.
    pub(crate) async fn spawn_defaults(
        &self,
        udid: &str,
        args: &[&str],
    ) -> Result<String, DeviceControlError> {
        let mut did_not_start_err = None;
        for program in DEFAULTS_PROGRAMS {
            let argv: Vec<&str> = ["spawn", udid, program]
                .into_iter()
                .chain(args.iter().copied())
                .collect();
            match simctl_run(&argv).await {
                Err(e) if did_not_start(&e) => did_not_start_err = Some(e),
                other => return other,
            }
        }
        // Every spelling failed to start: the last one's own error, which
        // names the argv and the simulator's words.
        Err(did_not_start_err.expect("DEFAULTS_PROGRAMS is not empty"))
    }

    /// The value of `com.apple.keyboard.preferences`
    /// `AutomaticMinimizationEnabled` on this simulator.
    ///
    /// What it does to the keyboard is not settled: on 2026-09-25 a flow
    /// was red twice with the key set and green at once after `defaults
    /// delete`, but on iOS 27 (and a later iOS 26.5 simulator) a focused
    /// field shows the keyboard with it set. Read so a keyboard wait's
    /// failure can mention it, not to explain one. `Ok(None)` when the key
    /// is unset or its value is not a boolean; neither is "off".
    ///
    /// Only read, never written: it is the owner's setting.
    pub async fn keyboard_minimization(
        &self,
        udid: &str,
    ) -> Result<Option<bool>, DeviceControlError> {
        match self
            .spawn_defaults(
                udid,
                &[
                    "read",
                    "com.apple.keyboard.preferences",
                    "AutomaticMinimizationEnabled",
                ],
            )
            .await
        {
            Ok(out) => Ok(parse_defaults_bool(&out)),
            Err(DeviceControlError::NonZeroExit { ref stderr, .. })
                if defaults_key_is_absent(stderr) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Delete a single key from an app's NSUserDefaults domain with
    /// `defaults delete` run inside the sim, through its cfprefsd (a
    /// host-side plist edit would race that cache). `Ok(false)` when the
    /// key or domain was already absent: the contract is "key absent".
    /// (expo-dev-launcher replays its last deep link from such a key.)
    ///
    /// **Terminate the app first** — a running process has its
    /// defaults cached in-memory and may rewrite the key at exit.
    pub async fn user_defaults_delete(
        &self,
        udid: &str,
        bundle_id: &str,
        key: &str,
    ) -> Result<bool, DeviceControlError> {
        match self.spawn_defaults(udid, &["delete", bundle_id, key]).await {
            Ok(_) => Ok(true),
            // `defaults delete` exits non-zero and says so on stderr for
            // both a missing key and a missing domain. Both are the
            // target state.
            Err(DeviceControlError::NonZeroExit { stderr, .. })
                if defaults_key_is_absent(&stderr) =>
            {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// `xcrun simctl erase <udid>` — wipe device contents.
    pub async fn erase(&self, udid: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["erase", udid]).await.map(drop)
    }

    /// `xcrun simctl install <udid> <app-path>` — install a `.app` bundle.
    pub async fn install(&self, udid: &str, app_path: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["install", udid, app_path]).await.map(drop)
    }

    /// `xcrun simctl terminate <udid> <bundle-id>`; an app that was not running is already ended.
    pub async fn terminate(&self, udid: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        let ended = simctl_run(&["terminate", udid, bundle_id]).await;
        ended.map(drop).or_else(terminate::not_running_is_done)
    }

    /// `xcrun simctl launch <udid> <bundleId>` → parse `"<bundle>: <pid>"`.
    pub async fn launch(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<LaunchResult, DeviceControlError> {
        self.launch_with_args(udid, bundle_id, &[]).await
    }

    /// `xcrun simctl launch <udid> <bundleId> -- <arg>...` — launch with a
    /// process-level argument vector. Empty `args` is equivalent to
    /// [`Self::launch`]. Mirrors maestro yaml `launchApp.arguments`.
    pub async fn launch_with_args(
        &self,
        udid: &str,
        bundle_id: &str,
        args: &[String],
    ) -> Result<LaunchResult, DeviceControlError> {
        self.launch_with_args_and_env(udid, bundle_id, args, &[])
            .await
    }

    /// Like [`Self::launch_with_args`] but also sets `SIMCTL_CHILD_*`
    /// envp on the simctl process so the launched app can read
    /// deploy-time vars via `ProcessInfo().environment["KEY"]`.
    /// `child_env` keys without the `SIMCTL_CHILD_` prefix get it added
    /// automatically (per [`compose_child_env`] semantics). Useful for
    /// prelaunching an app before any `openLink` so iOS treats the
    /// subsequent URL handoff as in-app routing instead of cross-app,
    /// side-stepping the SpringBoard "Open in '`<App>`'?" confirmation
    /// dialog.
    pub async fn launch_with_args_and_env(
        &self,
        udid: &str,
        bundle_id: &str,
        args: &[String],
        child_env: &[(&str, &str)],
    ) -> Result<LaunchResult, DeviceControlError> {
        let mut argv: Vec<&str> = vec!["launch", udid, bundle_id];
        if !args.is_empty() {
            argv.push("--");
            for a in args {
                argv.push(a.as_str());
            }
        }
        let composed = compose_child_env(child_env);
        let out = simctl_run_env(&argv, &composed).await?;
        // Output format: `com.example.app: 12345\n`
        let pid_str =
            out.rsplit(':')
                .next()
                .map(str::trim)
                .ok_or_else(|| DeviceControlError::Malformed {
                    subcommand: "launch".into(),
                    detail: format!("unexpected stdout shape: {}", out.trim()),
                })?;
        let pid: u32 = pid_str.parse().map_err(|_| DeviceControlError::Malformed {
            subcommand: "launch".into(),
            detail: format!("non-numeric pid in stdout: {}", out.trim()),
        })?;
        Ok(LaunchResult { pid })
    }

    /// Reset every privacy permission granted to `bundle_id` on the
    /// sim: `xcrun simctl privacy <udid> reset all <bundle-id>`.
    /// Companion to [`Self::clear_app_sandbox`] on the in-place
    /// `launchApp: clearState: true` path, which replaces
    /// `simctl uninstall + install` — that pairing triggers iOS 26.5
    /// XCUITest binding loss plus a ReportCrash "`<app>` quit
    /// unexpectedly" dialog.
    pub async fn privacy_reset_all(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["privacy", udid, "reset", "all", bundle_id]).await?;
        Ok(())
    }

    /// Whether the bundle is installed on the sim, without touching it.
    ///
    /// `get_app_container` is the canonical probe -- it exits non-zero
    /// for a bundle that is not there. `clear_app_sandbox` already knew
    /// that, but it wipes the sandbox on its way past, so nothing that
    /// only wanted to ask could use it.
    ///
    /// The caller that needs this is `foreground`. XCUITest's
    /// `.activate()` does not fail on a missing bundle -- it waits for
    /// an app that will never come to the front, and it waits on the
    /// main actor, so every later request that needs the app waits with
    /// it. On 2026-08-29 one flow naming an Android package did that to
    /// the release corpus: the runner wedged, XCTest's watchdog killed
    /// it, and the twenty-three flows after it reported `runner
    /// unreachable`. The runner cannot defend itself once `.activate()`
    /// is called, so the question has to be asked before it is.
    pub async fn app_is_installed(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<bool, DeviceControlError> {
        match simctl_run(&["get_app_container", udid, bundle_id, "app"]).await {
            Ok(_) => Ok(true),
            // Only the message that means the app is absent. simctl exits
            // non-zero for a udid it does not know too, and answering
            // `false` there would say "that app is not installed" about a
            // device that does not exist -- a plausible sentence, and the
            // wrong one. Measured on 2026-08-29: a missing app gives
            // `NSPOSIXErrorDomain, code=2` / `No such file or directory`,
            // a missing device gives `Invalid device: <udid>`. Anything
            // else is an unknown and stays loud.
            Err(DeviceControlError::NonZeroExit { ref stderr, .. })
                if stderr.contains("No such file or directory") =>
            {
                Ok(false)
            }
            Err(other) => Err(other),
        }
    }

    /// `xcrun simctl openurl <udid> <url>` — open a URL on the device.
    ///
    /// **URL bytes are passed to `xcrun simctl` verbatim** — no
    /// parsing, no percent-encoding rewrite, no query-string
    /// stripping. Verified by [`openurl_argv`] (test-visible helper)
    /// and its unit test asserting query-params like
    /// `?url=http%3A%2F%2Flocalhost%3A8081` reach the argv byte-for-byte.
    /// Consequently, if the target app's URL router (e.g.
    /// expo-dev-client 57.0.5) shows a picker instead of
    /// auto-connecting, the URL reached it intact and the problem
    /// lives on the URL-router side.
    pub async fn open_url(&self, udid: &str, url: &str) -> Result<(), DeviceControlError> {
        let argv = openurl_argv(udid, url);
        let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        simctl_run(&refs).await?;
        Ok(())
    }
}

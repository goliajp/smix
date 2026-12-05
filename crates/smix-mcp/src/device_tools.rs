use crate::*;

#[tool_router(router = device_router, vis = "pub(crate)")]
impl SmixMcpService {
    // --- device lifecycle -------------------------------------------
    //
    // These exist so a conversation can start from nothing. Without them
    // the device came from `SMIX_UDID` in the client's config file — set
    // before anyone said a word, unchangeable without a restart — and the
    // runner had to be brought up by a human in another terminal.

    #[tool(
        description = "List the simulators available to drive, with their UDID, name and state. Call this first when no device is bound; pass one of the UDIDs to smix_use."
    )]
    /// CLI: smix sim list
    async fn smix_devices(&self) -> Result<CallToolResult, McpError> {
        let simctl = smix_simctl::SimctlClient::new();
        let devices = simctl
            .list_devices()
            .await
            .map_err(|e| McpError::internal_error(format!("simctl: {e}"), None))?;
        let listed: Vec<_> = devices
            .iter()
            .filter(|d| d.is_available)
            .map(|d| {
                serde_json::json!({
                    "udid": d.udid,
                    "name": d.name,
                    "state": d.state,
                })
            })
            .collect();
        let json = serde_json::to_string_pretty(&listed).unwrap_or_default();
        Ok(CallToolResult::success(vec![ContentBlock::text(json)]))
    }

    #[tool(
        description = "Bind this session to a simulator and bring its runner up, booting the device if needed. Everything else drives whatever this last chose. Call it again with another UDID to switch."
    )]
    /// CLI: smix runner up
    async fn smix_use(
        &self,
        Parameters(params): Parameters<UseParams>,
    ) -> Result<CallToolResult, McpError> {
        let (udid, port) = smix_mcp::resolve_use(&params.udid, params.port)
            .map_err(|why| McpError::invalid_params(why, None))?;
        smix_mcp::use_may_start(params.bundle_id.as_deref(), &udid)
            .map_err(|why| McpError::invalid_params(why, None))?;

        // Already here: bringing the runner up again would restart the app
        // and drop whatever state the conversation had built up.
        //
        if let Some(current) = self.session.current()
            && current.udid == udid
            && current.port == port
            // health-decider: whether this server is already driving the
            // device the caller named, and can go on driving it.
            && smix_capsule::health_ok(port)
        {
            // `/health` answering is not the same as the session working:
            // it is a closure over a boot date and never touches the app
            // binding, so a reinstall leaves it saying 200 while every
            // real call fails. Saying "already driving" there hands the
            // agent a device it cannot drive.
            // Named when the caller named one. This tool is the case the
            // naming was written for: the session on this port may have
            // been brought up by somebody else, so "some app is drivable"
            // and "the app you asked for is drivable" are not the same
            // answer.
            if let Some(why) =
                smix_capsule::runner::probe_session_for(port, params.bundle_id.as_deref())
                    .unusable_because()
            {
                return Err(McpError::internal_error(
                    format!(
                        "the runner on port {port} answers /health, but its session \
                         is not usable: {why}. That happens when the app is \
                         reinstalled or terminated out from under the runner.\n\
                         Recover it in place, then use this tool again:\n  \
                         smix runner cycle"
                    ),
                    None,
                ));
            }
            return Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                "already driving {} on port {port}",
                udid
            ))]));
        }

        // Waits for the device to finish booting: a runner started on one
        // still coming up exits with status 65 and no test run. And the
        // boot is recorded, by the rule `smix sim boot` uses — ours only if
        // it was off — so `smix down` turns off what this turned on and
        // nothing else.
        let simctl = smix_simctl::SimctlClient::new();
        let was_up = simctl.booted_now(&udid).await.map_err(|e| {
            let why = format!("whether {udid} was on could not be read ({e}); not booted");
            McpError::internal_error(format!("{why} — see `xcrun simctl list devices`"), None)
        })?;
        simctl
            .boot_and_wait(&udid, std::time::Duration::from_secs(120))
            .await
            .map_err(|e| McpError::internal_error(format!("boot {}: {e}", udid), None))?;
        let recorded = smix_capsule::runner::machine_leases().and_then(|leases| {
            smix_lease::store::record_boot(&leases, &udid, !was_up).map_err(|e| e.to_string())
        });
        if let Err(e) = recorded {
            eprintln!("warning: boot not recorded in the device ledger: {e}");
        }

        let root = std::env::current_dir()
            .map_err(|e| McpError::internal_error(format!("cwd: {e}"), None))?;
        // Blocking: `up` spawns xcodebuild and waits on /health, and the
        // rmcp handler is async, so it goes to a blocking thread rather
        // than stalling the runtime for the length of a build.
        let udid_up = udid.clone();
        let bundle = params.bundle_id.clone();
        tokio::task::spawn_blocking(move || {
            smix_capsule::runner::up(
                &root,
                &udid_up,
                port,
                bundle.as_deref(),
                None,
                smix_capsule::runner::UpOptions {
                    record_enabled: false,
                    supervise: false,
                    attach_without_relaunch: false,
                    force_recover: false,
                },
            )
        })
        .await
        .map_err(|e| McpError::internal_error(format!("runner up panicked: {e}"), None))?
        .map_err(|e| McpError::internal_error(format!("runner up: {e}"), None))?;

        // `up` has just built the forward, so this is the one moment on
        // the lazy path where asking who holds the port is both
        // meaningful and answerable — at server startup nobody holds it
        // yet, and warning there would fire every session until it
        // taught everyone to ignore it.
        {
            use smix_sdk::port_owner::{Verdict, ask_ios, decide};
            if let Verdict::Refuse { reason } = decide(port, Some(udid.as_str()), &ask_ios(port)) {
                return Err(McpError::internal_error(
                    format!("runner up: port {port} is not this device's: {reason}"),
                    None,
                ));
            }
        }

        // Rebuild rather than reconfigure: an App is bound to its port at
        // construction, so switching device means a new one.
        let mut next = App::connect_to_runner_lazy(port, Some(udid.as_str()));
        next = next.with_udid(udid.clone());

        // Announce the binding, so a `smix run` or a destructive CLI
        // command aimed at the same device is refused rather than landing
        // in the middle of an agent's session. Best-effort in one
        // direction only: a machine with no ledger directory has nothing
        // to write, which is the state every caller was in before leases
        // existed — but an actual refusal is surfaced, because that one
        // means somebody else is working. The ledger does not depend on
        // standing in a workspace: this server once held a lease that
        // went missing because it was written in a tree nobody else was
        // standing in.
        if let Some(leases) = smix_lease::store::LeaseDir::machine() {
            match next.hold_device_lease(&leases, &udid, &smix_capsule::reconcile::Reconciler) {
                Ok(settled) => {
                    for report in settled {
                        eprintln!("settled first: {}", report.line);
                    }
                }
                Err(e) => return Err(McpError::internal_error(e.to_string(), None)),
            }
        }

        // iOS driving happens inside a session; leaving the caller to open
        // one is a second, undiscoverable step.
        if let Some(bundle) = params.bundle_id.as_deref() {
            next.open_session_in_place(bundle, true)
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        }
        *self.app.lock().await = next;

        self.session.bind(smix_mcp::Bound {
            udid: udid.clone(),
            port,
        });
        self.activity.touch();
        self.activity.reset_beat();
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "driving {} on port {port}",
            udid
        ))]))
    }

    #[tool(
        description = "Take the runner down and unbind this session's device. Leaves the simulator booted — shutting down a device someone else may be using is not this tool's call."
    )]
    /// CLI: smix runner down
    async fn smix_release(&self) -> Result<CallToolResult, McpError> {
        let Some(bound) = self.session.release() else {
            return Ok(CallToolResult::success(vec![ContentBlock::text(
                "nothing was bound".to_string(),
            )]));
        };
        let port = bound.port;
        self.give_back(&mut *self.app.lock().await, port).await?;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "released {} on port {port}",
            bound.udid
        ))]))
    }
}

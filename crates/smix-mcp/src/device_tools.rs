use crate::*;
use smix_mcp::read_back::{self, ReadBack};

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
        description = "Bind this session to a simulator and bring its runner up, booting the device if needed. Everything else drives whatever this last chose. Call it again with another UDID to switch. Answers verified: true when the runner's port answers /health afterwards, and fails when the port refuses a connection, with the error's data naming what was read; a read that gives nothing either way answers verified: false with the reason."
    )]
    /// CLI: smix runner up
    async fn smix_use(
        &self,
        Parameters(params): Parameters<UseParams>,
    ) -> Result<CallToolResult, McpError> {
        let target = smix_mcp::resolve_use(&params.udid, params.port)
            .map_err(|why| McpError::invalid_params(why, None))?;
        let (udid, port) = (target.id.clone(), target.port);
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
            return tap_report::acted(
                "smix_use",
                format!("already driving {udid} on port {port}"),
                &ReadBack::of_runner(port, true, &smix_capsule::read_health(port)),
            );
        }

        // Waits for the device to finish booting: a runner started on one
        // still coming up exits with status 65 and no test run. And the
        // boot is recorded, by the rule `smix sim boot` uses — ours only if
        // it was off — so `smix down` turns off what this turned on and
        // nothing else.
        let root = std::env::current_dir()
            .map_err(|e| McpError::internal_error(format!("cwd: {e}"), None))?;
        let udid_up = udid.clone();
        let bundle = params.bundle_id.clone();
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let request = smix_capsule::bring_up::RunnerRequest::Apple {
                target: smix_capsule::runner::RunnerTarget::Simulator,
                bundle: bundle.as_deref(),
                project: None,
                options: Default::default(),
            };
            runtime.block_on(smix_capsule::bring_up::bring_up(
                &smix_target::Host::open(&root),
                &root,
                &udid_up,
                port,
                request,
                |_| async { Ok(()) },
            ))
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
        let mut next = smix_mcp::app_for(&target);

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

        // iOS driving happens inside a session, and Android's names the app;
        // leaving that to the caller is a second, undiscoverable step.
        if let Some(bundle) = params.bundle_id.as_deref() {
            next.attach_in_place(bundle, true)
                .await
                .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
        }
        *self.app.lock().await = Some(next);

        self.session.bind(smix_mcp::Bound {
            udid: udid.clone(),
            kind: target.kind,
            port,
        });
        self.activity.touch();
        self.activity.reset_beat();
        tap_report::acted(
            "smix_use",
            format!("driving {udid} on port {port}"),
            &ReadBack::of_runner(port, true, &smix_capsule::read_health(port)),
        )
    }

    #[tool(
        description = "Take the runner down and unbind this session's device. Leaves the simulator booted — shutting down a device someone else may be using is not this tool's call. Answers verified: true when the runner's port refuses a connection afterwards, and fails when the port still answers /health, with the error's data naming what was read; a read that gives nothing either way is verified: false with the reason, and so is a release with nothing bound."
    )]
    /// CLI: smix runner down
    async fn smix_release(&self) -> Result<CallToolResult, McpError> {
        let Some(bound) = self.session.release() else {
            return tap_report::acted(
                "smix_release",
                "nothing was bound",
                &ReadBack::unread(read_back::NOTHING_BOUND),
            );
        };
        let port = bound.port;
        let stopped = self
            .give_back(&mut *self.app.lock().await, &bound.udid, port)
            .await?;
        tap_report::acted(
            "smix_release",
            format!("released {} on port {port}", bound.udid),
            &ReadBack::of_release(port, &stopped),
        )
    }
}

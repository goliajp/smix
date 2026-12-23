use crate::*;
use smix_mcp::device_hold;
use smix_mcp::read_back::{self, ReadBack};
use smix_target::Platform;

mod android;
mod ios;

#[tool_router(router = device_router, vis = "pub(crate)")]
impl SmixMcpService {
    // --- device lifecycle -------------------------------------------
    //
    // These exist so a conversation can start from nothing. Without them
    // the device came from `SMIX_UDID` in the client's config file — set
    // before anyone said a word, unchangeable without a restart — and the
    // runner had to be brought up by a human in another terminal.

    #[tool(
        description = "List the devices: the iOS simulators, the Android emulators that are running, and every device registered on this machine, each with its udid, name, state, kind, platform and alias. usable says whether smix_use takes it, and why says why not: an emulator smix did not start, one that is not up, an iPhone or iPad. An unregistered phone is not listed. Call this first when no device is bound; pass the udid or the alias of a usable one to smix_use. A list that could not be read is said in a second text."
    )]
    /// CLI: smix sim list
    async fn smix_devices(&self) -> Result<CallToolResult, McpError> {
        let listed = tokio::task::spawn_blocking(|| {
            let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
            smix_mcp::devices::devices_listed(&smix_target::Host::open(&cwd), |device| {
                smix_capsule::device_fence::check(device)
                    .err()
                    .map(String::from)
            })
        })
        .await
        .map_err(|e| McpError::internal_error(format!("listing panicked: {e}"), None))?;
        let json = serde_json::to_string_pretty(&listed.rows).unwrap_or_default();
        let mut said = vec![ContentBlock::text(json)];
        if !listed.not_read.is_empty() {
            said.push(ContentBlock::text(listed.not_read.join("\n")));
        }
        Ok(CallToolResult::success(said))
    }

    #[tool(
        description = "Bind this session to an iOS simulator, an Android emulator or an Android phone registered with `smix sim register`, and bring its runner up. Whether a phone is registered is for its owner to decide: ask them first, never run that command on your own. A simulator that is off is booted; an emulator is not: start it with `smix sim boot` first, since one started any other way is refused. A device another session holds is refused and left alone. Everything else drives whatever this last chose. Call it again with another udid to switch. Answers verified: true when the runner's port answers /health afterwards, and fails when the port refuses a connection, with the error's data naming what was read; a read that gives nothing either way answers verified: false with the reason."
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

        // The App is held until the device is bound: an idle release in
        // between would stop the runner this brings up.
        let mut slot = self.app.lock().await;

        // after the wait for the lock, which another tool can hold for long
        smix_mcp::may_reach(target.kind, &udid)
            .map_err(|kept| McpError::invalid_params(kept.why().to_string(), None))?;

        // Already here: bringing the runner up again would restart the app
        // and drop whatever state the conversation had built up.
        let platform = Platform::of(target.kind);
        let bundle = params.bundle_id.as_deref();
        let same = self
            .session
            .current()
            .is_some_and(|current| current.udid == udid && current.port == port);
        if same
            && match platform {
                Platform::Ios => ios::already_driving(port, bundle)?,
                Platform::Android => device_hold::already_driving(
                    &target,
                    bundle.unwrap_or_default(),
                    slot.as_mut(),
                    smix_capsule::runner_android::resumed_package,
                )
                .map_err(|why| McpError::internal_error(why, None))?,
            }
        {
            return tap_report::acted(
                "smix_use",
                format!("already driving {udid} on port {port}"),
                &ReadBack::of_runner(port, true, &smix_capsule::read_health(port)),
            );
        }

        let app = params.bundle_id.clone();
        match platform {
            Platform::Ios => ios::bring_up(&target, app).await?,
            Platform::Android => android::bring_up(&target, app).await?,
        }

        // Rebuild rather than reconfigure: an App is bound to its port at
        // construction, so switching device means a new one.
        // On the same Android device the App stays: its lease remembers what
        // it was taken over with, which a release leaves there.
        let driven = match platform {
            Platform::Android if same => slot.take(),
            Platform::Android | Platform::Ios => None,
        };
        let kept = driven.is_some();
        let mut next = driven.unwrap_or_else(|| smix_mcp::app_for(&target));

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
        let ready = async {
            if !device_hold::holds(&next, &udid)
                && let Err(why) = device_hold::hold(&mut next, &udid)
            {
                let said = device_hold::left_running(&why, &udid, port);
                return Err(McpError::internal_error(said, None));
            }

            // iOS driving happens inside a session, and Android's names the
            // app; leaving that to the caller is a second, undiscoverable step.
            if let Some(bundle) = bundle {
                next.attach_in_place(bundle, true)
                    .await
                    .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
            }
            Ok(())
        }
        .await;
        // the session is still bound to a device it had, with its lease
        if ready.is_ok() || kept {
            *slot = Some(next);
        }
        ready?;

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
        description = "Take the runner down and unbind this session's device. Leaves the device booted — shutting down a device someone else may be using is not this tool's call. Answers verified: true when the runner's port refuses a connection afterwards, and fails when the port still answers /health, with the error's data naming what was read; a read that gives nothing either way is verified: false with the reason, and so is a release with nothing bound, and one of a device a scope (`smix lease acquire`) keeps this session off or of a phone that is no longer registered: there the runner is left as it is and only this session's lease is given back."
    )]
    /// CLI: smix runner down
    async fn smix_release(&self) -> Result<CallToolResult, McpError> {
        let mut app = self.app.lock().await;
        let Some(bound) = self.session.current() else {
            return tap_report::acted(
                "smix_release",
                "nothing was bound",
                &ReadBack::unread(read_back::NOTHING_BOUND),
            );
        };
        if let Err(kept) = smix_mcp::may_reach(bound.kind, &bound.udid) {
            let lease = device_hold::leave(app.as_mut(), &bound.udid)
                .map_err(|why| McpError::internal_error(why, None))?;
            self.session.release();
            return tap_report::acted(
                "smix_release",
                format!("unbound {}. {}", bound.udid, kept.left(lease)),
                &ReadBack::unread(read_back::RUNNER_LEFT),
            );
        }
        let port = bound.port;
        if let Some(app) = app.as_mut() {
            device_hold::take(app, bound.kind, &bound.udid)
                .map_err(|why| McpError::internal_error(why, None))?;
        }
        let stopped = self.give_back(&mut app, &bound).await?;
        self.session.release();
        tap_report::acted(
            "smix_release",
            format!("released {} on port {port}", bound.udid),
            &ReadBack::of_release(port, &stopped),
        )
    }
}

//! The server's half of giving a quiet device back: the watch that
//! notices, the heartbeat that lets a refusal say how quiet, and the
//! release `smix_release` shares.

use std::time::{Duration, Instant};

use rmcp::ErrorData as McpError;
use smix_mcp::{Bound, Released, Route, release_route};
use smix_sdk::App;

use crate::SmixMcpService;

impl SmixMcpService {
    /// A tool is about to run against the bound device: note it, and keep
    /// the ledger's heartbeat within a minute of it.
    pub(crate) fn note_command(&self, app: &App, udid: &str) {
        self.activity.drove();
        if !app.holds_device_lease() || !self.activity.beat_due() {
            return;
        }
        let beat = smix_capsule::runner::machine_leases()
            .and_then(|leases| smix_lease::beat::beat(&leases, udid).map_err(|e| e.to_string()));
        if let Err(e) = beat {
            eprintln!("warning: device ledger heartbeat not written: {e}");
        }
    }

    /// Take the bound device's runner down and give the device's lease back.
    /// The binding is the caller's to drop, once this has succeeded.
    pub(crate) async fn give_back(
        &self,
        app: &mut Option<App>,
        bound: &Bound,
    ) -> Result<Released, McpError> {
        // An MCP release runs without anyone watching, so it ends only the
        // bound device's runner: ending another session's runner from here
        // would be the same accident as before, with nobody present to
        // notice.
        let (udid, port, route) = (bound.udid.clone(), bound.port, release_route(bound.kind));
        let stopped = tokio::task::spawn_blocking(move || match route {
            Route::Apple => {
                let leases = smix_capsule::runner::machine_leases()?;
                smix_capsule::runner::down_bound(&leases, &udid, port)
                    .map(Released::Apple)
                    .map_err(|e| e.to_string())
            }
            // the device has one runner, whichever port reaches it
            Route::Android => smix_capsule::runner_android::down_with(&udid, false)
                .map(|()| Released::Android)
                .map_err(|e| e.to_string()),
        })
        .await
        .map_err(|e| format!("runner down panicked: {e}"))
        .and_then(|stopped| stopped.map_err(|e| format!("runner down: {e}")))
        .map_err(|e| {
            McpError::internal_error(smix_mcp::session::still_bound(&e, &bound.udid), None)
        })?;
        // The lease is what told everybody else the device was taken;
        // left behind, it keeps the next `smix run` waiting on a session
        // that has already ended.
        if let Some(app) = app
            && let Err(e) = app.release_device_lease()
        {
            eprintln!("warning: device lease not released: {e}");
        }
        Ok(stopped)
    }
}

/// Give the bound device back once no command has come for `limit`.
pub(crate) async fn watch(service: SmixMcpService, limit: Duration) {
    let mut failed: Option<Instant> = None;
    let tick = (limit / 4).clamp(Duration::from_secs(1), Duration::from_secs(60));
    loop {
        tokio::time::sleep(tick).await;
        let after_failure = failed.map(|at| at.elapsed());
        if service.session.current().is_none()
            || !smix_mcp::idle::due(service.activity.idle(), limit, after_failure)
        {
            continue;
        }
        // A tool in flight holds the app; the next tick will look again.
        let Ok(mut app) = service.app.try_lock() else {
            continue;
        };
        let idle = service.activity.idle();
        if idle < limit {
            continue;
        }
        let Some(bound) = service.session.current() else {
            continue;
        };
        if let Err(kept) = smix_mcp::may_reach(bound.kind, &bound.udid) {
            match smix_mcp::device_hold::leave(app.as_mut(), &bound.udid) {
                Ok(lease) => {
                    let udid = &bound.udid;
                    let why = smix_mcp::idle::unbound_untouched_note(udid, idle, &kept.left(lease));
                    eprintln!("{why}");
                    service.session.let_go(why);
                    failed = None;
                }
                Err(e) => {
                    eprintln!("idle release of {}: {e}", bound.udid);
                    failed = Some(Instant::now());
                }
            }
            continue;
        }
        // driving an iOS device that SMIX_UDID named takes no lease, so what
        // says that its runner is this session's to stop is a tool's use of it
        let ours = match release_route(bound.kind) {
            Route::Apple => service.activity.driven(),
            Route::Android => false,
        } || app
            .as_ref()
            .is_some_and(|app| smix_mcp::device_hold::holds(app, &bound.udid));
        if !ours {
            let why = smix_mcp::idle::unbound_note(&bound.udid, idle);
            eprintln!("{why}");
            service.session.let_go(why);
            failed = None;
            continue;
        }
        let why = smix_mcp::idle::released_note(&bound.udid, idle);
        match service.give_back(&mut app, &bound).await {
            Ok(_) => {
                eprintln!("{why}");
                service.session.let_go(why);
                failed = None;
            }
            Err(e) => {
                eprintln!("idle release of {}: {}", bound.udid, e.message);
                failed = Some(Instant::now());
            }
        }
    }
}

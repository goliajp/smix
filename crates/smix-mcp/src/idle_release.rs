//! The server's half of giving a quiet device back: the watch that
//! notices, the heartbeat that lets a refusal say how quiet, and the
//! release `smix_release` shares.

use std::time::{Duration, Instant};

use smix_mcp::{Bound, Released, Route, device_hold, release_route};
use smix_sdk::App;

use crate::SmixMcpService;

/// Who asks for the bound device to be let go of.
#[derive(Clone, Copy)]
pub(crate) enum LetGoFor {
    /// `smix_release`: the caller says to stop the runner.
    Release,
    /// `smix_use` of another device: only a runner that is this session's.
    Move,
}

/// What letting the bound device go came to.
pub(crate) enum LetGo {
    /// Its runner was stopped.
    Stopped(Released),
    /// Its runner was left; the sentence says why.
    Left(String),
}

/// Why the bound device was not let go of.
pub(crate) enum NotLetGo {
    /// This session may not take it, or its lease was not given back.
    Refused(String),
    /// Its runner did not stop.
    NotStopped(String),
}

/// What stopping the runner on `device` came to, `kept` being why its lease
/// was not given back: a session that moves on while it holds the first
/// device's lease would hold two.
fn let_go(
    asked: LetGoFor,
    device: &str,
    stopped: Released,
    kept: Option<String>,
) -> Result<LetGo, NotLetGo> {
    match (asked, kept) {
        (LetGoFor::Move, Some(kept)) => Err(NotLetGo::NotStopped(format!(
            "the runner on {device} was stopped, and {kept}"
        ))),
        (LetGoFor::Move | LetGoFor::Release, _) => Ok(LetGo::Stopped(stopped)),
    }
}

impl SmixMcpService {
    /// Whether the bound device's runner is this session's to stop. Driving an
    /// iOS device that SMIX_UDID named takes no lease, so what says so there is
    /// a tool's use of it.
    pub(crate) fn ours(&self, app: Option<&App>, bound: &Bound) -> bool {
        let driven = match release_route(bound.kind) {
            Route::Apple => self.activity.driven() && !device_hold::is_another_s(&bound.udid),
            Route::Android => false,
        };
        driven || app.is_some_and(|app| device_hold::holds(app, &bound.udid))
    }

    /// Let the bound device go, for `asked`. The binding is the caller's to
    /// drop, once this has succeeded.
    pub(crate) async fn let_go_of(
        &self,
        app: &mut Option<App>,
        bound: &Bound,
        asked: LetGoFor,
    ) -> Result<LetGo, NotLetGo> {
        if let Err(kept) = smix_mcp::may_reach(bound.kind, &bound.udid) {
            return device_hold::leave(app.as_mut(), &bound.udid)
                .map(|lease| LetGo::Left(kept.left(lease)))
                .map_err(NotLetGo::Refused);
        }
        if let LetGoFor::Move = asked {
            device_hold::ledger_reads(app.as_ref(), &bound.udid).map_err(NotLetGo::Refused)?;
        }
        match asked {
            LetGoFor::Move if !self.ours(app.as_ref(), bound) => {
                return Ok(LetGo::Left(device_hold::not_this_session_s(&bound.udid)));
            }
            LetGoFor::Move | LetGoFor::Release => {}
        }
        if let Some(app) = app.as_mut() {
            device_hold::take(app, bound.kind, &bound.udid).map_err(NotLetGo::Refused)?;
        }
        let (stopped, kept) = self
            .give_back(app, bound)
            .await
            .map_err(NotLetGo::NotStopped)?;
        let_go(asked, &bound.udid, stopped, kept)
    }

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
    /// The binding is the caller's to drop, once this has succeeded. Beside
    /// what was stopped: why the lease was not given back, when it was not.
    async fn give_back(
        &self,
        app: &mut Option<App>,
        bound: &Bound,
    ) -> Result<(Released, Option<String>), String> {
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
        .and_then(|stopped| stopped.map_err(|e| format!("runner down: {e}")))?;
        // The lease is what told everybody else the device was taken;
        // left behind, it keeps the next `smix run` waiting on a session
        // that has already ended.
        let kept = app
            .as_mut()
            .and_then(|app| app.release_device_lease().err())
            .map(|e| format!("its lease was not given back: {e}"));
        if let Some(kept) = &kept {
            eprintln!("warning: {}: {kept}", bound.udid);
        }
        Ok((stopped, kept))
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
            match device_hold::leave(app.as_mut(), &bound.udid) {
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
        if !service.ours(app.as_ref(), &bound) {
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
                let why = smix_mcp::session::still_bound(&e, &bound.udid);
                eprintln!("idle release of {}: {why}", bound.udid);
                failed = Some(Instant::now());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_whose_lease_stayed_does_not_move() {
        let after = |asked, kept: Option<&str>| {
            let_go(asked, "A", Released::Android, kept.map(String::from))
        };
        let stayed = after(LetGoFor::Move, Some("its lease was not given back"));
        assert!(
            matches!(&stayed, Err(NotLetGo::NotStopped(why)) if why.contains("lease was not given")),
        );
        assert!(matches!(after(LetGoFor::Move, None), Ok(LetGo::Stopped(_))));
        // the caller asked for the runner to stop, and it did
        let released = after(LetGoFor::Release, Some("its lease was not given back"));
        assert!(matches!(released, Ok(LetGo::Stopped(_))));
    }
}

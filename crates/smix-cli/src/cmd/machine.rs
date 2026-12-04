//! The machine family: what this machine has and holds — status, cleanup, doctor, sessions, runners, `down`.

use crate::CliError;
use crate::RunnerAction;
use crate::SessionAction;
use crate::act;
use crate::cleanup_cmd;
use crate::cmd::smix_workspace_root;
use crate::down;
use crate::runner_list;
use crate::runner_target;
use crate::runner_target::runner_dial_port;
use std::process::ExitCode;

pub(crate) async fn cmd_session(action: SessionAction) -> Result<(), CliError> {
    match action {
        SessionAction::State { port, device } => {
            let p = runner_dial_port(port, device.as_deref())?;
            let client = runner_target::runner_client(p);
            let sessions = match client.list_sessions().await {
                Ok(resp) => serde_json::to_value(&resp.sessions).unwrap_or(serde_json::Value::Null),
                // Read-only: an unreachable runner is a state to report,
                // not an error to fail on — say so rather than pretend.
                Err(e) => serde_json::json!({ "unreachable": e.to_string() }),
            };
            let report = serde_json::json!({
                "port": p,
                "device": device,
                "sessions": sessions,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            Ok(())
        }
    }
}

pub(crate) async fn cleanup(dry_run: bool, orphans: bool) -> Result<ExitCode, CliError> {
    let owner = smix_lease::owners::current();
    Ok(cleanup_cmd::run(owner.as_deref(), dry_run, orphans).await)
}

pub(crate) async fn down(port: Option<u16>) -> Result<ExitCode, CliError> {
    let root = smix_workspace_root()?;
    down::run(&root, act::runner_port(port)?)
        .await
        .map_err(CliError::Other)?;
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn runner(action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        RunnerAction::List { prune } => {
            let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
            return Ok(std::process::ExitCode::from(runner_list::run(
                &leases, prune,
            )?));
        }
        RunnerAction::ListSessions { runner_port: port } => {
            let port = act::runner_port(port)?;
            let client = smix_runner_client::HttpRunnerClient::new(port);
            // `run` is already on the process runtime; a second
            // runtime here panics with "Cannot start a runtime
            // from within a runtime" on every call.
            let resp = client
                .list_sessions()
                .await
                .map_err(|e| CliError::Other(format!("/session/list: {e}")))?;
            if resp.sessions.is_empty() {
                println!("(no open sessions)");
            } else {
                println!(
                    "{:<38} {:<40} openedAtMs        lastActivatedAtMs",
                    "sessionId", "bundleId"
                );
                for s in &resp.sessions {
                    println!(
                        "{:<38} {:<40} {:<17} {}",
                        s.session_id, s.bundle_id, s.opened_at_ms, s.last_activated_at_ms,
                    );
                }
            }
        }
        _ => unreachable!("cmd::runner routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

//! The machine family: what this machine has and holds — cleanup and `down`.

use crate::CliError;
use crate::act;
use crate::cleanup_cmd;
use crate::cmd::smix_workspace_root;
use crate::down;
use crate::outcome::changes;
use std::process::ExitCode;

mod read_back;

pub(crate) async fn cleanup(dry_run: bool, orphans: bool) -> Result<ExitCode, CliError> {
    if orphans {
        let settings = crate::env_orphans::restore_left_changed(dry_run).await;
        let done = cleanup_cmd::reclaim_left_behind(dry_run)
            .await
            .and_then(|failed| settings.map(|s| (failed + s.failed, s.left)));
        return Ok(match done {
            Ok((0, left)) => {
                read_back::cleanup(None, dry_run, Some(&left)).await;
                ExitCode::SUCCESS
            }
            Ok(_) => ExitCode::from(1),
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        });
    }
    let owner = smix_lease::owners::current();
    let code = cleanup_cmd::run(owner.as_deref(), dry_run).await;
    if code == ExitCode::SUCCESS {
        read_back::cleanup(owner.as_deref(), dry_run, None).await;
    }
    Ok(code)
}

pub(crate) async fn down(port: Option<u16>) -> Result<ExitCode, CliError> {
    let root = smix_workspace_root()?;
    down::run(&root, act::runner_port(port)?)
        .await
        .map_err(CliError::Other)?;
    let (after, verified) = crate::cmd::host_read_back::swept(down::left_open());
    changes::DOWN
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
    Ok(ExitCode::SUCCESS)
}

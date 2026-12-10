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
        let reclaimed = cleanup_cmd::reclaim_left_behind(dry_run).await;
        // the rows kept are listed whichever half failed
        let (rows, failed) = match settings {
            Ok(s) => (Some(s.left), Ok(s.failed)),
            Err(e) => (None, Err(e)),
        };
        let why = match reclaimed.and_then(|devices| failed.map(|settings| devices + settings)) {
            Ok(0) => {
                read_back::cleanup(None, dry_run, rows.as_deref()).await;
                return Ok(ExitCode::SUCCESS);
            }
            Ok(n) => format!("{n} thing(s) could not be closed or put back; each is said above"),
            Err(e) => {
                eprintln!("error: {e}");
                e
            }
        };
        read_back::cleanup_failed(why, rows.as_deref());
        return Ok(ExitCode::from(1));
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

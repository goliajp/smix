//! The machine family: what this machine has and holds — cleanup and `down`.

use crate::CliError;
use crate::act;
use crate::cleanup_cmd;
use crate::cmd::smix_workspace_root;
use crate::down;
use std::process::ExitCode;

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

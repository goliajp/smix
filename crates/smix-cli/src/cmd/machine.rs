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
    let owner = smix_lease::owners::current();
    let code = cleanup_cmd::run(owner.as_deref(), dry_run, orphans).await;
    if code == ExitCode::SUCCESS {
        read_back::cleanup(owner.as_deref(), dry_run, orphans).await;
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

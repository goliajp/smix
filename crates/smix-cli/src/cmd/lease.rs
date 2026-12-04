//! The lease family: who holds which device, and moving the old registry into the machine store.

use crate::CliError;
use crate::SimAction;
use crate::lease_cmd;
use crate::scope_lease;
use crate::sim_migrate;
use std::process::ExitCode;
pub(crate) async fn lease(action: lease_cmd::LeaseAction) -> Result<ExitCode, CliError> {
    let code = match scope_lease::run(action).await? {
        Ok(code) => code,
        Err(action) => {
            let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
            lease_cmd::run(&leases, action).await?
        }
    };
    Ok(std::process::ExitCode::from(code))
}

pub(crate) async fn sim(action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Migrate { from, dry_run } => sim_migrate::migrate(from, dry_run)?,
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

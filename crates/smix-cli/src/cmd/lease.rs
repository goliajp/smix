//! The lease family: who holds which device.

use crate::CliError;
use crate::lease_cmd;
use crate::scope_lease;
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

//! The iOS half of `smix runner up`: admission, boot, the boot-time
//! settings and the runner, judged by the step that stopped it.

use super::whose_ios;
use crate::CliError;
use crate::device_ownership::BootClaim;
use crate::settings_cmd;
use smix_capsule::bring_up::{RunnerRequest, bring_up};
use smix_simctl::SimctlClient;
use std::cell::RefCell;
use std::path::Path;

/// Bring the runner up on `udid`, applying this machine's boot-time
/// settings to a simulator this command booted.
pub(crate) async fn up(
    root: &Path,
    udid: &str,
    port: u16,
    request: RunnerRequest<'_>,
) -> Result<(), CliError> {
    // the settings fail as a typed error, and the bring-up carries only
    // its sentence: the typed one is kept here to be the answer
    let prepared: RefCell<Option<CliError>> = RefCell::new(None);
    let brought = bring_up(crate::host::host(), root, udid, port, request, |claim| {
        let prepared = &prepared;
        async move {
            if claim == BootClaim::ClaimAsOurs {
                settings_cmd::defaults::apply_at_boot(&SimctlClient::new(), udid, udid)
                    .await
                    .map_err(|e| {
                        let said = e.to_string();
                        prepared.replace(Some(e));
                        said
                    })?;
            }
            Ok(())
        }
    })
    .await;
    brought.map_err(|e| whose_ios::not_brought_up(e, prepared.into_inner()))
}

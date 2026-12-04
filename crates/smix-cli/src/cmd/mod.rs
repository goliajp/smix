//! Where each command runs: one file per command family. `sim` and `runner` hold
//! leaves of several families, so their routing is here.

pub(crate) mod act;
pub(crate) mod authoring;
pub(crate) mod bench;
pub(crate) mod capsule;
pub(crate) mod diagnostic;
pub(crate) mod lease;
pub(crate) mod machine;
pub(crate) mod run;
pub(crate) mod runner;
pub(crate) mod screen;
pub(crate) mod sim_app;
pub(crate) mod sim_io;
pub(crate) mod sim_power;
pub(crate) mod sim_registry;
pub(crate) mod sim_settings;
pub(crate) mod yaml;
use crate::CliError;
use crate::RunnerAction;
use crate::SimAction;
use crate::guard_destructive_action;
use crate::guard_sim_verb;
use crate::sim_device::sim_action_device;
use smix_simctl::SimctlClient;
use std::path::PathBuf;
use std::process::ExitCode;

pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    // one gate for every `sim` verb, before any arm runs;
    // governance before transport, so the person is told the rule
    guard_destructive_action(&action)?;
    if let Some(device) = sim_action_device(&action) {
        guard_sim_verb(&action, device)?;
    }
    match action {
        a @ (SimAction::List { .. }
        | SimAction::Unregister { .. }
        | SimAction::Resolve { .. }
        | SimAction::Register { .. }
        | SimAction::AllowDestructive { .. }) => sim_registry::sim(simctl, a).await,
        a @ SimAction::Migrate { .. } => lease::sim(a).await,
        a @ (SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Erase { .. }
        | SimAction::Budget(..)
        | SimAction::Repair { .. }
        | SimAction::Create(..)
        | SimAction::Delete { .. }) => sim_power::sim(simctl, a).await,
        a @ (SimAction::Posture { .. }
        | SimAction::Wake { .. }
        | SimAction::StayAwake { .. }
        | SimAction::Lock(..)
        | SimAction::Orientation(..)
        | SimAction::Appearance(..)
        | SimAction::Accessibility(..)
        | SimAction::Settings(..)
        | SimAction::Navigation(..)
        | SimAction::Split(..)
        | SimAction::Locale(..)
        | SimAction::Keyboard(..)) => sim_settings::sim(simctl, a).await,
        a @ (SimAction::Screenshot { .. }
        | SimAction::Reverse { .. }
        | SimAction::Log(..)
        | SimAction::Exec { .. }) => sim_io::sim(simctl, a).await,
        a @ (SimAction::Launch { .. }
        | SimAction::Terminate(..)
        | SimAction::Install { .. }
        | SimAction::Uninstall { .. }
        | SimAction::ClearData(..)
        | SimAction::Permission(..)
        | SimAction::Push(..)
        | SimAction::Notification(..)
        | SimAction::Frontmost { .. }
        | SimAction::Crashes { .. }
        | SimAction::Openurl { .. }
        | SimAction::KeychainReset { .. }) => sim_app::sim(simctl, a).await,
    }
}

pub(crate) async fn runner(action: RunnerAction) -> Result<ExitCode, CliError> {
    let root = smix_workspace_root()?;
    match action {
        a @ (RunnerAction::Up { .. }
        | RunnerAction::Forward { .. }
        | RunnerAction::Uninstall { .. }
        | RunnerAction::Down { .. }
        | RunnerAction::Cycle { .. }
        | RunnerAction::Supervise { .. }
        | RunnerAction::Install { .. }) => runner::runner(root, a).await,
        a @ (RunnerAction::List { .. } | RunnerAction::ListSessions { .. }) => {
            machine::runner(a).await
        }
    }
}

/// smix workspace root = nearest ancestor with a `.smix/` dir (env
/// SMIX_WORKSPACE overrides discovery).
pub(crate) fn smix_workspace_root() -> Result<PathBuf, CliError> {
    if let Some(p) = std::env::var_os("SMIX_WORKSPACE") {
        return Ok(PathBuf::from(p));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Other(format!("cannot determine cwd: {e}")))?;
    smix_capsule::runner::workspace_root(&cwd).ok_or_else(|| {
        CliError::Other(format!(
            "no .smix/ workspace found upward from {} — cd into the smix \
             workspace or set SMIX_WORKSPACE",
            cwd.display()
        ))
    })
}

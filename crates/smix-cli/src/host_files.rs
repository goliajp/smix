//! Which of a command's arguments are files on the machine it is typed on,
//! for `--host`, which runs the command on another one.
//!
//! Exhaustive on purpose, like `command_devices`: a new command has to say
//! here what it reads and writes before this compiles. A path left out
//! would be handed to the other machine as it is, and the command there
//! would read a file that is not there or write one nobody gets back.

use std::path::{Path, PathBuf};

use crate::lease_action::LeaseAction;
use crate::{AuthoringAction, Cmd, DiagnosticAction, RecordAction, RunnerAction, SimAction};

/// A path argument and what the command does with it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum File<'a> {
    /// Read: sent to the other machine first.
    Input(&'a Path),
    /// A flow: sent with the directory it is in, which holds what it
    /// refers to by relative path.
    Flow(&'a Path),
    /// Written: brought back to this path afterwards.
    Output(&'a Path),
}

/// What `--host` cannot do for this command, if anything.
pub(crate) fn refused(cmd: &Cmd) -> Option<&'static str> {
    match cmd {
        Cmd::Run(crate::RunArgs { nodes: Some(_), .. }) => {
            Some("`--nodes` already runs flows on other machines; give it the hosts instead")
        }
        _ => None,
    }
}

/// The local files `cmd` reads or writes.
pub(crate) fn of(cmd: &Cmd) -> Vec<File<'_>> {
    use File::{Flow, Input, Output};
    match cmd {
        Cmd::Init { app, .. } => app.iter().map(|p| Input(p)).collect(),
        Cmd::Bench {
            current_file,
            baseline_file,
            ..
        } => current_file
            .iter()
            .chain(baseline_file)
            .map(|p| Input(p))
            .collect(),
        Cmd::Tap(crate::TapArgs {
            then_screenshot, ..
        }) => then_screenshot.iter().map(|p| Output(p)).collect(),
        Cmd::RunScript(crate::RunScriptArgs { path, .. }) => vec![Flow(path)],
        Cmd::Run(crate::RunArgs {
            flows,
            apps_config,
            debug_output,
            fixture_registry,
            ..
        }) => flows
            .iter()
            .map(|p| Flow(p))
            .chain(apps_config.iter().chain(fixture_registry).map(|p| Input(p)))
            .chain(debug_output.iter().map(|p| Output(p)))
            .collect(),
        Cmd::Annotate {
            input,
            output,
            font,
            ..
        } => [Input(input), Output(output)]
            .into_iter()
            .chain(font.iter().map(|p| Input(p)))
            .collect(),
        Cmd::Sim { action } => sim(action),
        Cmd::Runner { action } => runner(action),
        Cmd::Authoring { action } => authoring(action),
        Cmd::Record { action } => match action {
            RecordAction::Start { output, .. } => vec![Output(output)],
            RecordAction::Stop { .. } | RecordAction::Status { .. } => Vec::new(),
        },
        Cmd::Diagnostic { action } => match action {
            // the store and Metro's log are files of the machine the
            // command runs on
            DiagnosticAction::Store { .. } | DiagnosticAction::Dump { .. } => Vec::new(),
        },
        Cmd::Lease { action } => lease(action),
        // registries and ledgers to fold in are that machine's own
        Cmd::Migrate { .. } => Vec::new(),
        Cmd::Status { .. }
        | Cmd::Cleanup { .. }
        | Cmd::Doctor { .. }
        | Cmd::Session { .. }
        | Cmd::Down { .. }
        | Cmd::Guard { .. }
        | Cmd::Capsule { .. }
        | Cmd::Find { .. }
        | Cmd::WaitFor { .. }
        | Cmd::Fill { .. }
        | Cmd::PressKey { .. }
        | Cmd::Swipe(_)
        | Cmd::Pinch(_)
        | Cmd::RotateCrown(_)
        | Cmd::LongPress(_)
        | Cmd::Drag(_)
        | Cmd::Hover(_)
        | Cmd::WindowSize(_)
        | Cmd::Scroll { .. }
        | Cmd::HideKeyboard(_)
        | Cmd::Tree { .. }
        | Cmd::Describe(_)
        | Cmd::SystemPopups { .. }
        | Cmd::SystemPopupAction { .. } => Vec::new(),
    }
}

fn sim(action: &SimAction) -> Vec<File<'_>> {
    match action {
        SimAction::Screenshot { out, .. } => vec![File::Output(out)],
        SimAction::Install { app_path, .. } => vec![File::Input(app_path)],
        // `-` is standard input, which ssh carries
        SimAction::Push(args) if args.payload != "-" => vec![File::Input(Path::new(&args.payload))],
        SimAction::Push(_) => Vec::new(),
        // registries to fold in are that machine's own
        SimAction::Migrate { .. } => Vec::new(),
        SimAction::List { .. }
        | SimAction::Resolve { .. }
        | SimAction::Register { .. }
        | SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Delete { .. }
        | SimAction::Erase { .. }
        | SimAction::Budget(_)
        | SimAction::Repair { .. }
        | SimAction::Posture { .. }
        | SimAction::Launch { .. }
        | SimAction::Terminate { .. }
        | SimAction::Uninstall { .. }
        | SimAction::ClearData(_)
        | SimAction::Reverse { .. }
        | SimAction::Wake { .. }
        | SimAction::StayAwake { .. }
        | SimAction::Permission { .. }
        | SimAction::Lock { .. }
        | SimAction::Notification(_)
        | SimAction::Frontmost { .. }
        | SimAction::Crashes { .. }
        | SimAction::Openurl { .. }
        | SimAction::Orientation { .. }
        | SimAction::Appearance { .. }
        | SimAction::Accessibility { .. }
        | SimAction::Settings(_)
        | SimAction::Navigation { .. }
        | SimAction::Create(_)
        | SimAction::Log { .. }
        | SimAction::Split { .. }
        | SimAction::AllowDestructive { .. }
        | SimAction::Unregister { .. }
        | SimAction::KeychainReset { .. }
        | SimAction::Locale { .. }
        | SimAction::Keyboard { .. }
        | SimAction::Exec { .. } => Vec::new(),
    }
}

fn runner(action: &RunnerAction) -> Vec<File<'_>> {
    match action {
        RunnerAction::Up { runner_project, .. }
        | RunnerAction::Cycle { runner_project, .. }
        | RunnerAction::Supervise { runner_project, .. } => {
            runner_project.iter().map(|p| File::Input(p)).collect()
        }
        RunnerAction::Install { path, .. } => path.iter().map(|p| File::Input(p)).collect(),
        RunnerAction::Down { .. }
        | RunnerAction::Forward { .. }
        | RunnerAction::Uninstall { .. }
        | RunnerAction::ListSessions { .. }
        | RunnerAction::List { .. } => Vec::new(),
    }
}

fn authoring(action: &AuthoringAction) -> Vec<File<'_>> {
    use File::{Input, Output};
    match action {
        AuthoringAction::Generate { input, output, .. } => vec![Input(input), Output(output)],
        AuthoringAction::TapRecord { output, .. }
        | AuthoringAction::CaptureTree { output, .. }
        | AuthoringAction::Record { output, .. } => vec![Output(output)],
        AuthoringAction::DiffTree { baseline, .. } => vec![Input(baseline)],
        AuthoringAction::Propose {
            flow,
            bundle,
            output,
            ..
        } => vec![Input(flow), Input(bundle), Output(output)],
        AuthoringAction::Suggest { .. } => Vec::new(),
    }
}

fn lease(action: &LeaseAction) -> Vec<File<'_>> {
    match action {
        // ledgers to fold in are that machine's own
        LeaseAction::Migrate { .. } => Vec::new(),
        LeaseAction::List
        | LeaseAction::Status { .. }
        | LeaseAction::Reconcile { .. }
        | LeaseAction::Claim { .. }
        | LeaseAction::Release { .. }
        | LeaseAction::Acquire { .. }
        | LeaseAction::Renew { .. }
        | LeaseAction::Scope { .. }
        | LeaseAction::Owner { .. }
        | LeaseAction::Prune { .. }
        | LeaseAction::History { .. } => Vec::new(),
    }
}

/// A path this machine's files are named by, as `PathBuf`.
pub(crate) fn path_of(f: &File<'_>) -> PathBuf {
    match f {
        File::Input(p) | File::Flow(p) | File::Output(p) => p.to_path_buf(),
    }
}

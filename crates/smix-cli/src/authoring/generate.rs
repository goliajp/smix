//! Recorded actions to a flow, and whose failure it is when an authoring
//! command's step from another crate fails.
//!
//! Every capture leg (iOS, Android, web) produces the same IRAction JSON;
//! this feeds it to the one platform-neutral generator, so a recording
//! from any platform becomes a flow.

use crate::CliError;
use smix_authoring_propose::{AmendError, ApplyError};
use smix_error::Cause;
use smix_recorder::{RecorderError, RecorderErrorReason};

/// Output format for `smix authoring generate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum GenFormat {
    Maestro,
    Rust,
}

/// Why recorded actions did not become a flow.
#[derive(Debug)]
pub enum GenerateError {
    /// The JSON is not a list of actions.
    Parse(serde_json::Error),
    Maestro(RecorderError),
    Rust(RecorderError),
}

impl std::fmt::Display for GenerateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GenerateError::Parse(e) => write!(f, "parse IRAction JSON: {e}"),
            GenerateError::Maestro(e) => write!(f, "generate maestro: {e}"),
            GenerateError::Rust(e) => write!(f, "generate rust: {e}"),
        }
    }
}

/// Who wrote the actions a flow is generated from.
#[derive(Clone, Copy)]
pub(crate) enum Recorded {
    /// A file the caller named.
    InAFile,
    /// The runner, in the session this command recorded.
    ByTheRunner,
}

impl GenerateError {
    /// The error as the command's, with whose failure it is.
    pub(crate) fn of(self, recorded: Recorded) -> CliError {
        let cause = match (&self, recorded) {
            (GenerateError::Parse(_), Recorded::InAFile) => Cause::Flow,
            // the runner answered and smix cannot read what it recorded
            (GenerateError::Parse(_), Recorded::ByTheRunner) => Cause::Smix,
            (GenerateError::Maestro(e) | GenerateError::Rust(e), _) => match e.reason {
                // a recording with nothing in it, or one this format the
                // caller asked for cannot write
                RecorderErrorReason::EmptySession | RecorderErrorReason::MalformedAction => {
                    Cause::Flow
                }
                // the local tool that tidies a recording
                RecorderErrorReason::CleanupFailed
                | RecorderErrorReason::CleanupEmptyOutput
                | RecorderErrorReason::CleanupInvalidOutput => Cause::Host,
            },
        };
        CliError::said(cause, self.to_string())
    }
}

/// Deserialize recorded `Vec<IRAction>` JSON and generate a flow. Pure — the
/// single source of generation is the `smix-recorder` stone.
pub fn generate_actions_json(
    input: &[u8],
    format: GenFormat,
    app_id: &str,
    test_fn_name: &str,
) -> Result<String, GenerateError> {
    let actions: Vec<smix_recorder::IRAction> =
        serde_json::from_slice(input).map_err(GenerateError::Parse)?;
    match format {
        GenFormat::Maestro => {
            smix_recorder::generate_maestro_yaml(&actions, app_id).map_err(GenerateError::Maestro)
        }
        GenFormat::Rust => smix_recorder::generate_rust(&actions, test_fn_name, app_id)
            .map_err(GenerateError::Rust),
    }
}

/// A failed `propose`, with whose failure each of its stages is.
pub(crate) fn not_amended(e: &AmendError) -> CliError {
    let cause = match e {
        // the flow file the caller named
        AmendError::ReadFlow(_) | AmendError::ParseFlow(_) => Cause::Flow,
        // the local tool, as the failure it came back with says
        AmendError::Propose(failure) => failure.cause,
        // the local tool answered with edits this flow cannot take
        AmendError::Apply(ApplyError::Invalid(_) | ApplyError::NoSelector { .. }) => Cause::Host,
        // steps smix parsed and edited that it cannot write back
        AmendError::Emit(_) => Cause::Smix,
    };
    CliError::said(cause, format!("propose: {e:?}"))
}

/// A tree or a recording of smix's own that it cannot read or write as JSON.
pub(crate) fn own_json(what: &str, e: &serde_json::Error) -> CliError {
    CliError::said(Cause::Smix, format!("{what}: {e}"))
}

/// A file of this machine's that could not be written.
pub(crate) fn not_written(path: &std::path::Path, e: &std::io::Error) -> CliError {
    CliError::host(format!("write {}: {e}", path.display()))
}

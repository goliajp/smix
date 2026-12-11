//! Recorded actions to a flow, and whose failure it is when an authoring
//! command's step from another crate fails.
//!
//! Every capture leg (iOS, Android, web) produces the same IRAction JSON;
//! this feeds it to the one platform-neutral generator, so a recording
//! from any platform becomes a flow.

use crate::CliError;
use smix_adapter_maestro::EmitError;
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
                // the generator built a flow it could not serialize
                RecorderErrorReason::SerializeFailed => Cause::Smix,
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
        AmendError::ReadFlow(_)
        | AmendError::ParseFlow(_)
        // a step the caller wrote that the parser takes and maestro yaml
        // has no spelling for
        | AmendError::EmitFlow(EmitError::Unsupported { .. }) => Cause::Flow,
        // the local tool, as the failure it came back with says
        AmendError::Propose(failure) => failure.cause,
        // the local tool answered with edits this flow cannot take, or
        // with a selector maestro yaml cannot write
        AmendError::Apply(ApplyError::Invalid(_) | ApplyError::NoSelector { .. })
        | AmendError::Emit(EmitError::Unsupported { .. }) => Cause::Host,
        // the yaml writer failing on steps smix assembled
        AmendError::EmitFlow(EmitError::Serialize(_))
        | AmendError::Emit(EmitError::Serialize(_)) => Cause::Smix,
    };
    let said = match e {
        // the sentence of an emit failure names no stage beyond `Emit`,
        // as it did before the caller's steps were emitted on their own
        AmendError::EmitFlow(inner) => format!("propose: Emit({inner:?})"),
        AmendError::ReadFlow(_)
        | AmendError::ParseFlow(_)
        | AmendError::Propose(_)
        | AmendError::Apply(_)
        | AmendError::Emit(_) => format!("propose: {e:?}"),
    };
    CliError::said(cause, said)
}

/// A tree or a recording of smix's own that it cannot read or write as JSON.
pub(crate) fn own_json(what: &str, e: &serde_json::Error) -> CliError {
    CliError::said(Cause::Smix, format!("{what}: {e}"))
}

/// A file of this machine's that could not be written.
pub(crate) fn not_written(path: &std::path::Path, e: &std::io::Error) -> CliError {
    CliError::host(format!("write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reasons no generator gives today, and the stages of `propose`
    /// and the JSON of smix's own that no command line reaches.
    #[test]
    fn what_no_command_line_reaches_is_judged_from_its_type() {
        let reasons = [
            RecorderErrorReason::CleanupFailed,
            RecorderErrorReason::CleanupEmptyOutput,
            RecorderErrorReason::CleanupInvalidOutput,
        ];
        let mut judged = 0;
        for reason in reasons {
            for recorded in [Recorded::InAFile, Recorded::ByTheRunner] {
                let e = GenerateError::Rust(RecorderError::new(reason, "the tool said no"));
                let e = e.of(recorded);
                assert_eq!(e.whose(), Cause::Host, "{reason}");
                assert_eq!(
                    e.to_string(),
                    format!("generate rust: RecorderError[{reason}]: the tool said no")
                );
                judged += 1;
            }
        }
        assert_eq!(judged, 6);

        // a step that cannot be written back is driven from the command
        // line; the yaml writer failing is not, at either stage
        let unwritten = || EmitError::Serialize("no".into());
        for e in [
            AmendError::EmitFlow(unwritten()),
            AmendError::Emit(unwritten()),
        ] {
            let e = not_amended(&e);
            assert_eq!(e.whose(), Cause::Smix);
            assert_eq!(e.to_string(), r#"propose: Emit(Serialize("no"))"#);
        }
        let no_selector = ApplyError::NoSelector {
            step_index: 0,
            verb: "back",
        };
        assert_eq!(
            not_amended(&AmendError::Apply(no_selector)).whose(),
            Cause::Host
        );

        let unwritten = RecorderError::new(RecorderErrorReason::SerializeFailed, "no");
        for recorded in [Recorded::InAFile, Recorded::ByTheRunner] {
            let e = GenerateError::Maestro(unwritten.clone()).of(recorded);
            assert_eq!(e.whose(), Cause::Smix);
            assert_eq!(
                e.to_string(),
                "generate maestro: RecorderError[serialize-failed]: no"
            );
        }

        let not_json = serde_json::from_str::<u8>("x").expect_err("not a number");
        let e = own_json("parse tree", &not_json);
        assert_eq!(e.whose(), Cause::Smix);
        assert_eq!(e.to_string(), format!("parse tree: {not_json}"));
    }
}

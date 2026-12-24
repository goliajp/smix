//! A run that stopped before its first step, and what it says.

use super::*;

/// A run that stopped before its first step: the exit code, and the
/// sentence for stderr.
pub(in crate::entry) struct Stopped {
    pub(in crate::entry) code: u8,
    pub(in crate::entry) said: String,
    /// Whose failure it is.
    pub(in crate::entry) cause: Cause,
}

impl Stopped {
    pub(in crate::entry) fn new(cause: Cause, code: u8, said: String) -> Self {
        Self { code, said, cause }
    }

    /// A phone that may not be reached, with what is `left` on it.
    pub(in crate::entry) fn unregistered(why: &smix_target::Unregistered, left: String) -> Self {
        let left = if left.is_empty() {
            left
        } else {
            format!("\n{left}")
        };
        Self::new(why.cause(), 1, format!("error: {why}{left}"))
    }

    /// A flow that did not parse: the flow's when it is written wrong, the
    /// machine's when it, or a file it names, could not be read.
    pub(in crate::entry) fn parse(e: &crate::ParseError, said: String) -> Self {
        let cause = if e.flow_is_invalid() {
            Cause::Flow
        } else {
            Cause::Host
        };
        Self::new(cause, parse_error_exit(e), said)
    }
}

/// What a run that reached no step prints with the JSON format: the flow
/// it was, and why it did not start, under the names a run that failed in
/// a step uses, and whose failure it is. A batch then answers once for
/// every flow it was given.
pub fn unstarted_report(
    flow: &Path,
    said: &str,
    cause: Cause,
) -> serde_json::Map<String, serde_json::Value> {
    let said = said.strip_prefix("error: ").unwrap_or(said);
    [
        ("ok", false.into()),
        ("flow", flow.display().to_string().into()),
        ("runOutcome", "failure".into()),
        ("cause", cause.as_str().into()),
        ("warnings", serde_json::json!([])),
        ("error", said.into()),
    ]
    .into_iter()
    .map(|(name, value): (&str, serde_json::Value)| (name.to_string(), value))
    .chain(smix_driver::chain::listed(&[]))
    .collect()
}

/// What a run was doing when it stopped before its first step. One exit
/// code is given at more than one of them, so a record of the run that
/// names why it stopped reads this beside the code.
///
/// The enum is exhaustive on purpose: a reader matches every variant with
/// no catch-all arm, so a variant added here is a breaking change and
/// comes with a major version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoppedAt {
    /// Reading the flow file, the files it names and the apps config.
    ReadingTheFlow,
    /// Reading the device registry, which could not be read, for a device
    /// that simctl's list or its serial does not show to be a simulator or
    /// an emulator.
    ReadingTheRegistry,
    /// Asking the registry whether the device, a phone, is registered: it
    /// is not.
    AskingForTheRegistration,
    /// Asking simctl whether a device the registry does not settle is a
    /// simulator, which simctl did not answer.
    AskingSimctl,
    /// Asking whether a physical device was opted in to what the flow does.
    AskingForTheOptIn,
    /// Reaching the runner on the port and seeing whose device it drives.
    ReachingTheRunner,
    /// Opening the runner session the steps go through.
    OpeningTheSession,
    /// Quietening animations and bringing the app to the foreground.
    PreparingTheDevice,
}

/// Say why the run stopped, and return its exit code.
pub(in crate::entry) fn stopped_before_a_step(
    args: &FlowArgs,
    s: &Stopped,
    at: StoppedAt,
    outcome: &mut FlowOutcome,
) -> u8 {
    eprintln!("{}", s.said);
    if args.format == OutputFormat::Json {
        let report = serde_json::Value::Object(unstarted_report(&args.flow, &s.said, s.cause));
        println!("{report}");
        outcome.reported_json = true;
    }
    outcome.stopped = Some(at);
    s.code
}

//! Flow execution entry point — shared by `smix run` (in smix-cli) and
//! the legacy `smix-maestro test` binary. Both call [`run_flow`] with
//! the same args; the surface routing stays in their respective binaries.

use crate::{Adapter, AppsConfig, RunError, RunReport, RunStepReport, parse_flow_file};
use smix_driver::Platform as DriverPlatform;
use smix_sdk::App;
use smix_sdk::{Cause, ExpectationFailure, FailureCode, FailureInit};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod step_summary;
pub(crate) use step_summary::summarize_step;

mod prepare;
use prepare::*;
mod report;
use report::*;
pub use report::{StoppedAt, parse_error_exit, unstarted_report};
mod run;
use run::*;

/// Target platform for a flow run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowPlatform {
    /// iOS Simulator via XCUITest runner.
    Ios,
    /// Android emulator via Kotlin instrumentation runner.
    Android,
}

impl FlowPlatform {
    fn to_driver(self) -> DriverPlatform {
        match self {
            Self::Ios => DriverPlatform::Ios,
            Self::Android => DriverPlatform::Android,
        }
    }
}

/// Output format for `smix run`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// Default. Human-readable stderr summary + `to_prompt` failure
    /// block on stderr. stdout is quiet on success.
    #[default]
    Human,
    /// stderr keeps human summary; stdout emits a single top-level
    /// JSON object at exit time containing run report + any terminal
    /// ExpectationFailure. Consumers `JSON.parse(runCmd(...).stdout)`.
    Json,
    /// JUnit XML output. stdout emits a `<testsuite>` with one
    /// `<testcase>` per yaml flow processed; failures carry the smix
    /// error message + failure code in a `<failure>` sub-element.
    Junit,
}

/// All inputs to a single flow run.
pub struct FlowArgs {
    /// Path to the flow yaml file.
    pub flow: PathBuf,
    /// Optional device UDID (iOS) or device id (Android, e.g. `emulator-5554`).
    /// If `None`, falls back to platform default (env / auto-pick).
    pub udid: Option<String>,
    /// Bundle id / Android package override. `None` = use the flow's
    /// own `appId:` (or `app:` via apps-config). The doc here used to
    /// claim the yaml header overrides this field while the session
    /// opened before the yaml was even parsed — combined with the CLI
    /// defaulting this to a literal `com.example.app`, the quickstart
    /// form (`smix run flow.yaml --device X`) could not drive any real
    /// app.
    pub bundle_id: Option<String>,
    /// Runner HTTP port.
    pub runner_port: u16,
    /// Skip the initial `App::foreground` call. Use when the app is
    /// already on screen.
    pub no_launch: bool,
    /// Leave the device's animation settings alone.
    ///
    /// Off by default, which is the point: a run wants the screen to
    /// stop moving, and `waitForAnimationToEnd` exists as compensation
    /// for the state nobody wanted. Set it when motion is the subject —
    /// recording a demo, or a visual-regression baseline whose frames
    /// include a transition.
    pub animations: bool,
    /// Target platform.
    pub platform: FlowPlatform,
    /// Optional `smix-apps.yaml` cross-platform resolver config.
    pub apps_config: Option<PathBuf>,
    /// Env vars for yaml `${NAME}` interpolation. CLI
    /// `--env KEY=VAL` (repeatable) → this vec. Merged with the
    /// inherited process env by `run_flow` (CLI wins).
    pub env_vars: Vec<(String, String)>,
    /// Output directory for per-step JSON events + run summary. When
    /// Some, `run_flow` writes `run-summary.json` at the end + per-step
    /// files during execution. Matches Maestro's `--debug-output`
    /// semantics.
    pub debug_output: Option<PathBuf>,
    /// Verbose logging. Turns on debug-level tracing for adapter / sdk /
    /// driver crates. Default keeps info.
    pub verbose: bool,
    /// Output format for the final summary / failure. Default `Human`.
    pub format: OutputFormat,
    /// When true, send `App-Activate: true` on every runner request so
    /// XCUITest `.activate()`s the resolved target before operating.
    /// Opt-in via `smix run --activate`.
    pub auto_activate: bool,
    /// Metro log source URL. `ws://...` starts a WebSocket subscriber;
    /// `file://<path>` starts a file tail. None → no metro tail
    /// (`expect.signal` verbs will error if used).
    pub metro_log_url: Option<String>,
    /// Read the app's own log on its device as a signal source as well:
    /// the iOS unified log (subsystem = the app's bundle id) or Android's
    /// logcat (the app's uid), live from the start of the run.
    pub app_log: bool,
    /// More files to tail as signal sources, beside the others (a dev
    /// server's log, say). Every source feeds the same `expect.signal`.
    pub log_files: Vec<std::path::PathBuf>,
    /// Append an implicit `expect.signal { regex }` step at the end of
    /// the flow.
    pub await_signal: Option<String>,
    /// Prepend an implicit `expect.signal { regex,
    /// timeoutMs }` step at the START of the flow, before any yaml
    /// step runs. Blocks until the regex is observed in the metro log
    /// tail. Symmetric to [`Self::await_signal`] which fires at end
    /// of flow. Requires `metro_log_url` also set — otherwise the
    /// gate-signal step errors with an actionable hint.
    pub gate_signal: Option<String>,
    /// Timeout (ms) for [`Self::gate_signal`]. Default
    /// 60_000. Zero disables the timeout (waits forever — usually not
    /// what you want in CI).
    pub gate_signal_timeout_ms: u64,
    /// Append an implicit `expectLogClean` step at the end of the flow.
    pub expect_log_clean: bool,
    /// Path to a JSON fixture registry file. When Some,
    /// `- fixture: <id>` yaml verbs resolve against this. None → the
    /// verb errors with an actionable hint.
    pub fixture_registry: Option<std::path::PathBuf>,
    /// Force key-event dispatch mode for text input verbs. Opt-in via
    /// `smix run --force-key-events`.
    pub force_key_events: bool,
    /// How taps wait for their target to stop moving; `None` keeps the
    /// driver's default. `smix run --settle-max-ms` / `--settle-frames`.
    pub settle: Option<smix_driver::settle::Settle>,
    /// End a wait for an element once the screen has been unchanged this
    /// long. `smix run --give-up-when-still-ms`.
    pub give_up_when_still: Option<std::time::Duration>,
    /// Disable auto-annotate on the `--debug-output` fail-PNG. Default
    /// false = annotate. Opt-out via `smix run --no-fail-annotate`.
    pub no_fail_annotate: bool,
    /// v2 break #3 switch injection. Each `Some` is a CLI-resolved value
    /// from `.smix/config.yaml switches.*` (config > `SMIX_*` env >
    /// default); `None` leaves the consumer on its own env fallback (the
    /// legacy `smix-maestro` binary passes `None`). `auto_ocr_fallback`
    /// and `ai_assertions` are set on the parser's thread-local override
    /// seam immediately before parse; the other two ride the App builder.
    pub auto_ocr_fallback: Option<bool>,
    /// See [`Self::auto_ocr_fallback`]. Injected onto the AI-assertion
    /// gate override seam.
    pub ai_assertions: Option<bool>,
    /// See [`Self::auto_ocr_fallback`]. Injected onto the App via
    /// `with_assert_screenshot_strict`.
    pub assert_screenshot_no_autorecord: Option<bool>,
    /// See [`Self::auto_ocr_fallback`]. Injected onto the App via
    /// `with_launch_fresh_force_reinstall`.
    pub launch_fresh_force_reinstall: Option<bool>,
}

/// What kind of device `udid` is registered as, and whether it was opted
/// in to having its own state changed; `None` when it is not registered.
///
/// It decides whether a flow reaches the device through its platform's
/// device tooling or a phone's, and whether steps that change the user's
/// own state (clipboard, location, photos, animations) may run on it.
pub fn registered_device(udid: &str) -> Option<(smix_simctl::registry::DeviceKind, bool)> {
    let cwd = std::env::current_dir().ok()?;
    let host = smix_target::Host::open(&cwd);
    let row = host.registered(udid)?;
    Some((row.kind, row.destructive_opt_in))
}

/// Run a flow file end-to-end; the [`ExitCode`] goes straight back from
/// `main`:
/// - 0  success
/// - 1  a flow file, or one it names, could not be read
/// - 2  no app to open, or an apps config that could not be used
/// - 3  a step failed at runtime
/// - 4  the flow file is invalid
/// - 6  runner unreachable
pub async fn run_flow(args: FlowArgs) -> ExitCode {
    ExitCode::from(run_flow_code(args).await)
}

/// The command line a flow run was started from. A message that tells
/// somebody which flag to pass names that command line's flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontEnd {
    /// `smix run`.
    SmixRun,
    /// `smix-maestro test`.
    SmixMaestro,
}

impl FrontEnd {
    /// The flag that names the app under test.
    pub(crate) fn app_flag(self) -> &'static str {
        match self {
            Self::SmixRun => "--app",
            Self::SmixMaestro => "--bundle-id",
        }
    }
}

/// [`run_flow`] for a command line other than `smix run`, which is the
/// one every other entry here speaks for.
pub async fn run_flow_from(front: FrontEnd, args: FlowArgs) -> ExitCode {
    let mut outcome = FlowOutcome::default();
    outcome.code = run_flow_inner(front, args, &mut outcome).await;
    ExitCode::from(printed(outcome))
}

/// [`run_flow`] returning the raw exit code. `ExitCode` deliberately
/// exposes no accessor, and the CLI needed the number for retry
/// attribution — it used to parse the Debug string, with parse failure
/// mapping to 0, i.e. "success".
pub async fn run_flow_code(args: FlowArgs) -> u8 {
    printed(run_flow_outcome(args).await)
}

fn printed(outcome: FlowOutcome) -> u8 {
    if let Some(suite) = &outcome.junit {
        println!(
            "{}",
            crate::junit::junit_document(std::slice::from_ref(suite))
        );
    }
    outcome.code
}

/// What one flow's run comes to: its exit code, and with `--junit`
/// its `<testsuite>` element, left to the caller to print — a caller
/// running several flows, or one flow more than once, puts them in one
/// document with [`crate::junit_document`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlowOutcome {
    /// The exit code [`run_flow_code`] would return.
    pub code: u8,
    /// The flow's `<testsuite>` when the format is JUnit.
    pub junit: Option<String>,
    /// Whether the run printed its JSON object: with the JSON format
    /// every run does, one stopped before its first step included.
    pub reported_json: bool,
    /// Where the run stopped, when it stopped before its first step.
    pub stopped: Option<StoppedAt>,
}

/// [`run_flow_code`] without printing the JUnit document: the flow's
/// suite comes back in [`FlowOutcome::junit`] instead. Every other output
/// is printed as before.
pub async fn run_flow_outcome(args: FlowArgs) -> FlowOutcome {
    let mut outcome = FlowOutcome::default();
    outcome.code = run_flow_inner(FrontEnd::SmixRun, args, &mut outcome).await;
    outcome
}

#[cfg(test)]
#[path = "entry/typing_tests.rs"]
mod typing_tests;

#[cfg(test)]
mod json_failure {
    use super::*;
    use smix_driver::chain::{Ended, FIELD, listed};
    use smix_sdk::{ExpectationFailure, FailureCode, FailureInit};

    /// The run's list of chains, empty when no step walked one.
    fn no_chains(said: &serde_json::Value) {
        assert_eq!(said[FIELD], serde_json::json!([]), "{said}");
    }

    fn payload(code: FailureCode) -> serde_json::Value {
        let f = ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "m".to_string(),
            ..FailureInit::caused_by(code.usual_cause())
        });
        json_failure_payload(
            Path::new("f.yaml"),
            &crate::RunError::Sdk(f),
            Some(3),
            &Recorded::default(),
        )
    }

    /// The step a run stopped in is named the way every other field is.
    #[test]
    fn a_failure_names_its_step_in_camel_case() {
        let said = payload(FailureCode::ElementNotFound);
        no_chains(&said);
        assert_eq!(said["failure"]["stepIndex"], 3, "{said}");
        assert!(said["failure"].get("step_index").is_none(), "{said}");
    }

    /// A failure that belongs to no step says so with a null, and a run
    /// stopped before its first step answers under the same names.
    #[test]
    fn a_failure_outside_any_step_names_no_step() {
        let f = ExpectationFailure::new(FailureInit {
            message: "m".to_string(),
            ..FailureInit::caused_by(smix_sdk::FailureCode::DriverError.usual_cause())
        });
        let said = json_failure_payload(
            Path::new("f.yaml"),
            &crate::RunError::Sdk(f),
            None,
            &Recorded::default(),
        );
        no_chains(&said);
        assert_eq!(said["failure"]["stepIndex"], serde_json::Value::Null);
        assert!(said["failure"].get("stepIndex").is_some(), "{said}");

        let stopped = unstarted_report(
            Path::new("f.yaml"),
            "error: parse f.yaml: bad",
            smix_sdk::Cause::Flow,
        );
        assert_eq!(
            serde_json::Value::Object(stopped),
            serde_json::json!({
                "ok": false,
                "flow": "f.yaml",
                "runOutcome": "failure",
                "cause": "flow",
                "error": "parse f.yaml: bad",
                (FIELD): [],
            })
        );
    }

    /// A run that ended in success counts its subflows under a camelCase
    /// name, beside `ok`.
    #[test]
    fn a_success_counts_its_subflows_in_camel_case() {
        let report = crate::RunReport {
            steps: vec![crate::RunStepReport::ExpandedSubflow {
                path: "sub.yaml".into(),
                inner: Box::default(),
            }],
            warnings: Vec::new(),
        };
        let timing = crate::RunTiming {
            total_ms: 0,
            setup_ms: 0,
            teardown_ms: 0,
            steps: Vec::new(),
        };
        let said =
            json_success_payload(Path::new("f.yaml"), &report, &Recorded::default(), &timing);
        no_chains(&said);
        assert_eq!(said["ok"], true, "{said}");
        assert_eq!(said["expandedSubflows"], 1, "{said}");
        assert_eq!(said["skipped"], 0, "{said}");
        assert!(said.get("expanded_subflows").is_none(), "{said}");
    }

    /// A reader of the JSON report can tell a verdict about the screen
    /// from smix being unable to look, without keeping its own list.
    #[test]
    fn a_failure_says_whether_it_judges_the_screen() {
        assert_eq!(
            payload(FailureCode::ElementNotFound)["failure"]["judgesTheScreen"],
            serde_json::Value::Bool(true)
        );
        assert_eq!(
            payload(FailureCode::DriverError)["failure"]["judgesTheScreen"],
            serde_json::Value::Bool(false)
        );
    }

    /// The line of a run that failed names whose failure it is beside
    /// `ok`, for every way a run fails, and a step's failure names it too.
    #[test]
    fn a_failed_run_names_whose_failure_it_is() {
        let timing = crate::RunTiming {
            total_ms: 0,
            setup_ms: 0,
            teardown_ms: 0,
            steps: Vec::new(),
        };
        let step = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "m".to_string(),
            ..FailureInit::caused_by(smix_sdk::Cause::Device)
        });
        let mut walked = 0;
        for (err, cause) in [
            (crate::RunError::Sdk(step), "device"),
            (crate::RunError::UnknownDirection("sideways".into()), "flow"),
            (crate::RunError::RunFlowCycle("a.yaml".into()), "flow"),
            (crate::RunError::Io("a.yaml: gone".into()), "host"),
        ] {
            let said = json_failure_line(
                Path::new("f.yaml"),
                &err,
                Some(1),
                &Recorded::default(),
                &timing,
            );
            no_chains(&said);
            assert_eq!(said["ok"], false, "{said}");
            assert_eq!(said["cause"], cause, "{said}");
            if let crate::RunError::Sdk(_) = err {
                assert_eq!(said["failure"]["cause"], cause, "{said}");
            }
            walked += 1;
        }
        assert_eq!(walked, 4);
    }

    /// A step's failure line lists the chains the run walked beside its
    /// failure, a miss included.
    #[test]
    fn a_failed_step_lists_the_chains_walked() {
        let chains = vec![(1, Ended::Missed { passes: 2 })];
        let f = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "m".to_string(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        });
        let said = json_failure_payload(
            Path::new("f.yaml"),
            &crate::RunError::Sdk(f),
            Some(1),
            &Recorded {
                steps: vec![],
                chains: chains.clone(),
            },
        );
        let list = said[FIELD].as_array().expect("a list");
        assert_eq!(list.len(), 1, "{said}");
        assert_eq!(list[0], listed(&chains)[FIELD][0], "{said}");
    }
}

use super::*;
use crate::runner_state::{Lookup, find_recorded};
use smix_lease::ProcIdentity;

/// Bring the runner up on `udid`. Blocks until `/health` answers 200 or
/// the timeout ([`up_timeout_secs`]) expires.
///
/// `runner_project` — optional explicit path to `SmixRunner.xcodeproj`.
/// When `None`, uses [`resolve_runner_project`] cascade against `root`.
///
/// With `opts.supervise`, after `/health` returns 200 spawn a detached
/// `smix runner supervise` process, record its pid in the device's
/// ledger, and return. `runner down` cascades a SIGTERM to that pid before tearing
/// down xcodebuild.
pub fn up(
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    opts: UpOptions,
) -> Result<(), UpError> {
    up_on(
        root,
        udid,
        port,
        bundle,
        runner_project,
        opts,
        RunnerTarget::Simulator,
    )
    .map(|_| ())
}

/// [`up`], with the device world said explicitly (the target carries the
/// signing team, which only the physical path has). Production comes
/// through here with the real bring-up.
#[allow(
    clippy::too_many_arguments,
    reason = "The public runner entry point accepts the project and selected target separately from the launch options"
)]
pub fn up_on(
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    opts: UpOptions,
    target: RunnerTarget<'_>,
) -> Result<Option<ProcIdentity>, UpError> {
    let leases = machine_leases().map_err(UpError::NoLedgers)?;
    up_admitted(
        &mut RealBringUp,
        &leases,
        root,
        udid,
        port,
        bundle,
        runner_project,
        opts,
        target,
    )
}

/// Bring the runner up, retrying once as an attach if the first attempt
/// times out. `attempter` performs a single bring-up; production passes
/// [`RealBringUp`], and a test passes a fake that can make the first
/// attempt time out deterministically (so "really timed out, really
/// retried, really attached" can be watched on a device) without a
/// fragile clock race or a hidden switch on the production path.
///
/// Gives back the `xcodebuild` this started; `None` when a runner that was
/// up already was left or restarted in place.
#[allow(
    clippy::too_many_arguments,
    reason = "This entry point additionally injects the attempt implementation and lease directory"
)]
pub fn up_on_with(
    attempter: &mut dyn BringUpAttempter,
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    opts: UpOptions,
    target: RunnerTarget<'_>,
) -> Result<Option<ProcIdentity>, UpError> {
    let UpOptions {
        record_enabled,
        supervise,
        attach_without_relaunch,
        force_recover,
    } = opts;
    // Refuse to boot without --app unless the caller explicitly
    // opts in via SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE=1. The runner's
    // built-in default `com.apple.Preferences` silently latches every
    // `/tree` call to Preferences and every `takeScreenshot` to the
    // wrong app, which surfaces as baffling "empty tree" results —
    // so it's explicit-or-error.
    match bundle {
        Some(b) => {
            println!("[runner] target bundle-id: {b}");
        }
        None => {
            let bypass = std::env::var("SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if !bypass {
                return Err(UpError::NoApp);
            }
            eprintln!(
                "[runner] warning: no --app passed and \
                 SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE=1 set; latching to \
                 default com.apple.Preferences"
            );
        }
    }
    port_is_free_of_others(ledger, port, udid)?;
    smix_lease::reach::behind(port, udid);
    may_start(udid)?;
    // health-decider: whether this port is already serving, and what to
    // do about it when it is answering without serving.
    if health_ok(port) {
        let Some(recorded) = find_recorded(ledger, Lookup::Port(port))
            .map_err(|e| UpError::RunnerUnread(e.to_string()))?
        else {
            let evidence = crate::runner_state::legacy_evidence(root);
            return Err(UpError::Serving {
                by: ServedBy::Unrecorded,
                message: serving::unrecorded_on(port, evidence.as_deref()),
            });
        };
        let probe = probe_session_for(port, bundle);
        match decide_already_serving(
            Some(&recorded.state),
            port,
            udid,
            bundle,
            &probe,
            force_recover,
            None,
        ) {
            AlreadyServing::ReportUp { pid } => {
                println!("runner already up: udid={udid} port={port} pid={pid}");
                return Ok(None);
            }
            AlreadyServing::Recover { because, .. } => {
                println!("runner is up but {because} — cycling it in place");
                return cycle_recorded(
                    attempter,
                    ledger,
                    root,
                    recorded,
                    runner_project,
                    Some(target),
                    AskedBy::Command,
                )
                .map(Cycled::started)
                .map_err(|e| UpError::Cycle(Box::new(e)));
            }
            AlreadyServing::Refuse { by, message } => {
                return Err(UpError::Serving { by, message });
            }
        }
    }

    let timeout_secs = up_timeout_secs(IOS_UP_TIMEOUT_SECS).map_err(UpError::NotSeconds)?;
    let log = root.join(format!(".smix/runner/runner-{udid}.log"));

    // At most twice: launch-then-wait, and if that never finishes,
    // foreground-then-attach. The bound lives in `decide_after_timeout`,
    // which stops once `attach_already_tried` is set — so it is a rule
    // with a test rather than a comment next to a loop.
    let mut attach = attach_without_relaunch;
    let mut attach_already_tried = false;
    loop {
        may_start(udid)?;
        match attempter.attempt(
            ledger,
            root,
            udid,
            port,
            bundle,
            runner_project,
            target,
            record_enabled,
            supervise,
            attach,
            timeout_secs,
        )? {
            Attempt::Up { runner } => return Ok(Some(runner)),
            Attempt::TimedOut { last_session_gap } => {
                match decide_after_timeout(
                    target,
                    bundle,
                    attach,
                    attach_already_tried,
                    last_session_gap.as_deref(),
                    timeout_secs,
                    &crate::runner_log::tail(&log, 25),
                ) {
                    AfterTimeout::GiveUp { waited, message } => {
                        return Err(UpError::GaveUp { waited, message });
                    }
                    AfterTimeout::RetryAsAttach { because } => {
                        println!("{because}");
                        // Bring the app to the front ourselves. `activate`
                        // on an app that is not running still launches it,
                        // and that launch is the step the first attempt
                        // was waiting on — so the retry has to do it out
                        // here, where a failure is visible, rather than
                        // ask the runner to try the same thing again.
                        smix_simctl::blocking::launch_app(udid, bundle.unwrap_or_default())
                            .map_err(|error| UpError::Relaunch {
                                udid: udid.to_string(),
                                bundle: bundle.map(str::to_string),
                                error,
                            })?;
                        attach = true;
                        attach_already_tried = true;
                    }
                }
            }
        }
    }
}

/// Whether `udid` may still be given a runner.
fn may_start(udid: &str) -> Result<(), UpError> {
    smix_lease::reach::allowed(udid).map_err(|refused| {
        UpError::Attempt(AttemptError::Refused {
            refused,
            ended: None,
        })
    })
}

/// Performs a single runner bring-up. The seam that lets a device test
/// inject a first-attempt timeout while keeping the second attempt real.
pub trait BringUpAttempter {
    /// Run one bring-up and report whether the runner came up or the
    /// deadline passed.
    #[allow(
        clippy::too_many_arguments,
        reason = "The attempt interface passes the launch inputs and the selected target through to each attempt"
    )]
    fn attempt(
        &mut self,
        ledger: &smix_lease::store::LeaseDir,
        root: &Path,
        udid: &str,
        port: u16,
        bundle: Option<&str>,
        runner_project: Option<&Path>,
        target: RunnerTarget<'_>,
        record_enabled: bool,
        supervise: bool,
        attach: bool,
        timeout_secs: u64,
    ) -> Result<Attempt, AttemptError>;
}

/// The production attempter: one real `xcodebuild` bring-up.
pub struct RealBringUp;

impl BringUpAttempter for RealBringUp {
    #[allow(
        clippy::too_many_arguments,
        reason = "The real attempt implements the same injectable launch interface"
    )]
    fn attempt(
        &mut self,
        ledger: &smix_lease::store::LeaseDir,
        root: &Path,
        udid: &str,
        port: u16,
        bundle: Option<&str>,
        runner_project: Option<&Path>,
        target: RunnerTarget<'_>,
        record_enabled: bool,
        supervise: bool,
        attach: bool,
        timeout_secs: u64,
    ) -> Result<Attempt, AttemptError> {
        attempt_with_its_pipe(
            ledger,
            root,
            udid,
            port,
            bundle,
            runner_project,
            target,
            record_enabled,
            supervise,
            attach,
            timeout_secs,
            None,
        )
    }
}

mod admitted;
mod forwarding_through;
mod port_taken;
pub(super) use admitted::up_admitted;
pub use forwarding_through::BringUpForwardingThrough;
use port_taken::port_is_free_of_others;

/// How one bring-up ended.
pub enum Attempt {
    /// The runner is up and its session answers.
    Up {
        /// The `xcodebuild` this attempt started, as its ledger row has it.
        runner: ProcIdentity,
    },
    /// The deadline passed. `last_session_gap` is what the last
    /// otherwise-healthy poll was still missing, when there was one.
    TimedOut {
        /// What the last otherwise-healthy poll was still missing.
        last_session_gap: Option<String>,
    },
}

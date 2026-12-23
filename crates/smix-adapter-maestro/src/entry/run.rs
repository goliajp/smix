use super::*;
use crate::phone_gate::PhoneGate;

mod sources;
use sources::*;

pub(super) async fn run_flow_inner(args: FlowArgs, outcome: &mut FlowOutcome) -> u8 {
    let run_began = std::time::Instant::now();
    let (flow, apps, bundle_id) = match read_flow(&args) {
        Ok(v) => v,
        Err(s) => return stopped_before_a_step(&args, &s, StoppedAt::ReadingTheFlow, outcome),
    };
    let tail = smix_metro_log::MetroLogTail::new();
    if let Err(e) = tail.set_allowlist(&args.metro_log_allowlist) {
        let s = Stopped::new(Cause::Flow, 2, format!("error: metro log allowlist: {e}"));
        return stopped_before_a_step(&args, &s, StoppedAt::ReadingTheFlow, outcome);
    }
    let (seen, gate) = match know_the_device(&args) {
        Ok((seen, gate)) => (seen, std::sync::Arc::new(gate)),
        Err((s, at)) => return stopped_before_a_step(&args, &s, at, outcome),
    };
    let (app, bundle_id) = match connect_runner(&args, seen, bundle_id).await {
        Ok(v) => v,
        Err(s) => {
            let (s, at) = or_refused(&args, &gate, s, StoppedAt::ReachingTheRunner);
            return stopped_before_a_step(&args, &s, at, outcome);
        }
    };
    let holder = match open_session(&args, app, &bundle_id, &gate).await {
        Ok(v) => v,
        Err(s) => {
            let (s, at) = or_refused(&args, &gate, s, StoppedAt::OpeningTheSession);
            return stopped_before_a_step(&args, &s, at, outcome);
        }
    };
    if let Err(why) = gate.ask() {
        let s = Stopped::unregistered(&why, left_on(&args, &[]));
        return stopped_before_a_step(&args, &s, at(&why), outcome);
    }
    let holds_animations = match prepare_device(&args, &holder, seen, &bundle_id).await {
        Ok(v) => v,
        Err((s, holds_animations)) => {
            outcome.unregistered = close_down(holder, holds_animations, &gate, &mut vec![]).await;
            let (s, at) = or_refused(&args, &gate, s, StoppedAt::PreparingTheDevice);
            return stopped_before_a_step(&args, &s, at, outcome);
        }
    };
    // The step lines are written by the runtime as each one starts.
    //
    // They used to be written here, all of them, before the first one
    // ran — a listing wearing the words "per-step progress". A failure
    // then landed after the whole list, so it read as having happened
    // at the last step. A consumer attributed a failure to the wrong
    // verb on exactly that evidence, and reported it against the wrong
    // route; the misreading was the log's, not theirs.
    eprintln!("flow: {} steps", flow.steps.len());

    let base_dir = args
        .flow
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    // Build the env store: process env as the base + CLI
    // `--env KEY=VAL` overrides. Adapter.env consumes this.
    let mut env_store: std::collections::BTreeMap<String, String> = std::env::vars().collect();
    for (k, v) in &args.env_vars {
        env_store.insert(k.clone(), v.clone());
    }

    // Wire env + debug_output into the Adapter. Adapter writes per-step
    // JSON + on-fail screenshot into debug_output/; entry.rs adds the
    // aggregate run-summary.json at exit (below).
    let mut adapter = Adapter::new(holder.app(), base_dir).with_env(env_store);
    if let Some(device) = args.udid.as_deref() {
        adapter = adapter.with_device_id(device);
    }
    adapter = adapter.with_phone_gate(std::sync::Arc::clone(&gate));
    if let Some(dir) = args.debug_output.clone() {
        adapter = adapter.with_debug_output(dir);
    }
    // no_fail_annotate flows into the Adapter for the debug-output
    // fail-PNG auto-annotate opt-out.
    adapter = adapter.with_no_fail_annotate(args.no_fail_annotate);
    if let Some(cfg) = apps {
        adapter = adapter.with_apps(cfg, args.platform.to_driver());
    }

    // Attach fixture registry if configured.
    if let Some(path) = &args.fixture_registry {
        match smix_fixture::FixtureRegistry::load(path) {
            Ok(reg) => {
                adapter = adapter.with_fixture_registry(reg);
            }
            Err(e) => {
                eprintln!(
                    "WARN: fixture registry {}: {e}; `- fixture:` verbs will error",
                    path.display()
                );
            }
        }
    }

    // Every log source feeds one tail, which `expect.signal` reads. The
    // sources are stopped, and a log program waited for, before the
    // session closes; a metro url source stops when its handle drops,
    // since its connect runs outside any join. Standard input is among
    // the sources waited for: the next flow reads on where this one stopped.
    let any_source = args.metro_log_url.is_some() || args.app_log || !args.log_files.is_empty();
    if any_source {
        adapter = adapter.with_metro_tail(tail.clone());
    }
    let mut sources = start_sources(&args, &bundle_id, &tail, &gate).await;
    let metro_url = args.metro_log_url.as_deref();
    let from_stdin = metro_url.is_some_and(|url| url == "-" || url.starts_with("stdin://"));
    if from_stdin {
        sources.extend(smix_metro_log::StdinSubscriber::start(tail.clone()));
    }
    let _subscriber_guard = metro_url
        .filter(|_| !from_stdin)
        .and_then(|url| metro_source(url, tail.clone()));

    let setup_ms = run_began.elapsed().as_millis() as u64;
    let (mut result, interrupted_by) = raced(&mut adapter, &flow, &gate).await;
    // Snapshot per-step trace records BEFORE dropping
    // the adapter, so a failed run still surfaces its partial trace
    // in run-summary.json.
    let recorded = Recorded {
        steps: adapter.debug_records().to_vec(),
        chains: adapter.chains_walked().to_vec(),
        warnings: adapter.warnings(),
    };
    let last_step = adapter.stopped_in_step();
    let step_timings: Vec<crate::StepTiming> = adapter.step_timings().to_vec();
    let mut left = Vec::new();
    let settings = adapter.settings_changed();
    if !settings.is_empty() {
        left.push(format!("the settings it changed ({})", settings.join(", ")));
    }
    let steps_ended = std::time::Instant::now();
    drop(adapter);
    stop_sources(sources).await;
    outcome.unregistered = close_down(holder, holds_animations, &gate, &mut left).await;
    if let Some(why) = &outcome.unregistered {
        let said = format!("{why}\n{}", left_on(&args, &left));
        result = Err(ended_by(why.cause(), said));
    }
    let timing = crate::RunTiming {
        total_ms: run_began.elapsed().as_millis() as u64,
        setup_ms,
        teardown_ms: steps_ended.elapsed().as_millis() as u64,
        steps: step_timings,
    };

    outcome.reported_json = args.format == OutputFormat::Json;
    exit_code_of(
        &args,
        &mut outcome.junit,
        result,
        last_step,
        interrupted_by,
        recorded,
        timing,
    )
}

/// Start reading the log source `url` names into `tail`; `None`, with a
/// warning, for a URL of no known kind.
fn metro_source(
    url: &str,
    tail: smix_metro_log::MetroLogTail,
) -> Option<smix_metro_log::SubscriberHandle> {
    if let Some(path) = url.strip_prefix("file://") {
        Some(smix_metro_log::FileTailSubscriber::start(
            std::path::PathBuf::from(path),
            tail,
        ))
    } else if url.starts_with("ws://") || url.starts_with("wss://") {
        Some(smix_metro_log::WebSocketSubscriber::start(
            url.to_string(),
            tail,
        ))
    } else {
        eprintln!(
            "WARN: --metro-log-url {url} not recognized (expected ws:// | wss:// | file:// | - | stdin://); metro tail not started"
        );
        None
    }
}

/// Run the flow until it ends, a signal ends it, or its phone may not be
/// reached any more; with the signal's name.
///
/// On a signal the in-flight flow is abandoned (its next .await point drops
/// out), the caller closes the session, and the exit code is the
/// POSIX-conventional 130 (SIGINT) or 143 (SIGTERM). Without this, ctrl-C
/// would drop the tokio runtime and orphan the runner-side session until its
/// idle-close timer fired.
async fn raced(
    adapter: &mut Adapter<'_, App>,
    flow: &crate::Flow,
    gate: &PhoneGate,
) -> (Result<RunReport, RunError>, Option<&'static str>) {
    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    let sigterm = async {
        match sigterm.as_mut() {
            Some(s) => s.recv().await,
            None => std::future::pending().await,
        }
    };
    let signal = tokio::select! {
        ran = adapter.run(flow) => return (ran, None),
        why = gate.refused() => return (Err(ended_by(why.cause(), why.to_string())), None),
        _ = tokio::signal::ctrl_c() => "SIGINT",
        _ = sigterm => "SIGTERM",
    };
    eprintln!("interrupted ({signal}) — running session-close cascade");
    let said = format!("smix run interrupted by {signal}");
    (Err(ended_by(smix_sdk::Cause::Host, said)), Some(signal))
}

/// The failure of a run something other than its steps ended.
fn ended_by(cause: smix_sdk::Cause, message: String) -> RunError {
    RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..FailureInit::caused_by(cause)
    }))
}

/// `s` and where it stopped the run, or, when the phone may not be reached
/// any more, that: the failure is then only how the refusal looked there.
fn or_refused(
    args: &FlowArgs,
    gate: &PhoneGate,
    s: Stopped,
    stopped: StoppedAt,
) -> (Stopped, StoppedAt) {
    match gate.ask() {
        Ok(()) => (s, stopped),
        Err(why) => (Stopped::unregistered(&why, left_on(args, &[])), at(&why)),
    }
}

/// What a run that stops reaching its phone leaves on it. No animations: a
/// phone's are not turned off.
fn left_on(args: &FlowArgs, more: &[String]) -> String {
    let device = args.udid.as_deref().unwrap_or_default();
    smix_target::registration::left_on(device, args.runner_port, more)
}

/// Put back what the run changed and close its session, unless its phone may
/// not be reached any more: then nothing is sent, why is answered, and a
/// recording it had under way is added to what is `left` there.
async fn close_down(
    holder: AppHolder,
    holds_animations: bool,
    gate: &PhoneGate,
    left: &mut Vec<String>,
) -> Option<smix_target::Unregistered> {
    // never of a phone
    if holds_animations {
        crate::animations::put_back(holder.app()).await;
    }
    if let Err(why) = gate.ask() {
        // asks before it sends anything, and only a recording can be refused
        let stopped = holder.app().device().stop_recording().await;
        if matches!(stopped, Err(smix_simctl::DeviceControlError::Refused(_))) {
            left.push("the recording it had not finished".to_string());
        }
        return Some(why);
    }

    // Release the session (best-effort). Errors here are
    // warnings only: the flow's result is already captured. The
    // dispatch is a small POST /session/close and the runner's
    // idempotent contract means "already gone" is not an error.
    //
    // Best-effort session close under a tight 2 s
    // timeout even on interrupt paths, so ctrl-C actually terminates
    // instead of hanging behind a dead runner.
    if let AppHolder::Session(session) = holder {
        let close_fut = session.close();
        match tokio::time::timeout(std::time::Duration::from_secs(2), close_fut).await {
            Ok(Ok(_app)) => {}
            Ok(Err(e)) => eprintln!("WARN: /session/close failed at exit: {e}"),
            Err(_) => eprintln!(
                "WARN: /session/close timed out after 2s — session may linger \
                 until the runner's idle-close sweep fires"
            ),
        }
    }
    gate.refused_already()
}

fn exit_code_of(
    args: &FlowArgs,
    junit: &mut Option<String>,
    result: Result<RunReport, RunError>,
    last_step: Option<usize>,
    interrupted_by: Option<&'static str>,
    recorded: Recorded,
    timing: crate::RunTiming,
) -> u8 {
    // debug-output + json format handling. debug_output writes a
    // summary JSON at exit; format=Json emits the same to stdout.
    // Both work together (debug_output for the on-disk artifact,
    // format=Json for pipe consumption).
    if let Some(dir) = &args.debug_output
        && let Err(e) = write_debug_output(dir, args.flow.as_path(), &result, &recorded, &timing)
    {
        eprintln!("WARN: debug-output write failed: {e}");
    }

    print_time(&timing);
    match result {
        Ok(report) => {
            // With `OutputFormat::Json`, stdout is reserved for the single
            // top-level report JSON object. Skip the legacy human/stats
            // summary line (which was already JSON-shaped but under a
            // different schema).
            match args.format {
                OutputFormat::Json => emit_json_success(&args.flow, &report, &recorded, &timing),
                OutputFormat::Junit => {
                    *junit = Some(crate::junit::testsuite(
                        &args.flow,
                        Ok(&report),
                        timing.total_ms,
                    ))
                }
                OutputFormat::Human => print_summary(&report),
            }
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            match args.format {
                OutputFormat::Json => {
                    emit_json_failure(&args.flow, &e, last_step, &recorded, &timing)
                }
                OutputFormat::Junit => {
                    *junit = Some(crate::junit::testsuite(
                        &args.flow,
                        Err(&e),
                        timing.total_ms,
                    ))
                }
                OutputFormat::Human => {}
            }
            // POSIX-conventional exit codes for signal
            // interrupts override the RunError-based classification.
            match interrupted_by {
                Some("SIGINT") => 130,
                Some("SIGTERM") => 143,
                _ => run_error_to_exit(&e),
            }
        }
    }
}

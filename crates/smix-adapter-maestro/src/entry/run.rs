use super::*;

pub(super) async fn run_flow_inner(by: FrontEnd, args: FlowArgs, outcome: &mut FlowOutcome) -> u8 {
    let run_began = std::time::Instant::now();
    let (flow, apps, bundle_id) = match read_flow(&args, by) {
        Ok(v) => v,
        Err(s) => return stopped_before_a_step(&args, &s, StoppedAt::ReadingTheFlow, outcome),
    };
    let (app, registered, bundle_id) = match connect_runner(&args, bundle_id).await {
        Ok(v) => v,
        Err(s) => return stopped_before_a_step(&args, &s, StoppedAt::ReachingTheRunner, outcome),
    };
    let holder = match open_session(&args, app, &bundle_id).await {
        Ok(v) => v,
        Err(s) => return stopped_before_a_step(&args, &s, StoppedAt::OpeningTheSession, outcome),
    };
    let holds_animations = match prepare_device(&args, &holder, &registered, &bundle_id).await {
        Ok(v) => v,
        Err((s, holds_animations)) => {
            close_down(holder, holds_animations).await;
            return stopped_before_a_step(&args, &s, StoppedAt::PreparingTheDevice, outcome);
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
    // handles are dropped at scope exit, which stops their tasks.
    let tail = smix_metro_log::MetroLogTail::new();
    let any_source = args.metro_log_url.is_some() || args.app_log || !args.log_files.is_empty();
    if any_source {
        adapter = adapter.with_metro_tail(tail.clone());
    }
    let mut _source_guards: Vec<smix_metro_log::SubscriberHandle> = Vec::new();
    for path in &args.log_files {
        _source_guards.push(smix_metro_log::FileTailSubscriber::start(
            path.clone(),
            tail.clone(),
        ));
    }
    if args.app_log {
        match args.udid.as_deref() {
            Some(device) => {
                match crate::app_log::for_app(args.platform, device, &bundle_id).await {
                    Ok(Some((program, cmd_args))) => _source_guards.push(
                        smix_metro_log::ProcessSubscriber::start(program, cmd_args, tail.clone()),
                    ),
                    Err(e) => eprintln!("WARN: --app-log: {e}"),
                    Ok(None) => eprintln!(
                        "WARN: --app-log: {bundle_id} is not installed on {device}, so it has no log to read"
                    ),
                }
            }
            None => eprintln!("WARN: --app-log needs --device to know whose log to read"),
        }
    }
    let _subscriber_guard = args
        .metro_log_url
        .as_deref()
        .and_then(|url| metro_source(url, tail.clone()));

    // Race the flow
    // execution against SIGINT / SIGTERM. On signal we abandon the
    // in-flight flow (its next .await point drops out), run the
    // session-close cascade below, and exit with the POSIX-conventional
    // 130 (SIGINT) or 143 (SIGTERM). Without this handler, ctrl-C
    // would drop the tokio runtime and orphan the runner-side session
    // until its idle-close timer fired.
    let mut interrupted_by: Option<&'static str> = None;
    let setup_ms = run_began.elapsed().as_millis() as u64;
    let result = {
        let flow_task = adapter.run(&flow);
        tokio::pin!(flow_task);
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        let sigterm_fut = async {
            if let Some(s) = sigterm.as_mut() {
                s.recv().await;
            } else {
                std::future::pending::<Option<()>>().await;
            }
        };
        tokio::pin!(sigterm_fut);
        tokio::select! {
            r = &mut flow_task => r,
            _ = tokio::signal::ctrl_c() => {
                interrupted_by = Some("SIGINT");
                eprintln!("interrupted (SIGINT) — running session-close cascade");
                Err(crate::RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: "smix run interrupted by SIGINT".to_string(),
                    ..FailureInit::caused_by(smix_sdk::Cause::Host)
                })))
            },
            _ = &mut sigterm_fut => {
                interrupted_by = Some("SIGTERM");
                eprintln!("interrupted (SIGTERM) — running session-close cascade");
                Err(crate::RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: "smix run interrupted by SIGTERM".to_string(),
                    ..FailureInit::caused_by(smix_sdk::Cause::Host)
                })))
            },
        }
    };
    // Snapshot per-step trace records BEFORE dropping
    // the adapter, so a failed run still surfaces its partial trace
    // in run-summary.json.
    let debug_records: Vec<crate::StepDebugRecord> = adapter.debug_records().to_vec();
    let last_step = adapter.stopped_in_step();
    let step_timings: Vec<crate::StepTiming> = adapter.step_timings().to_vec();
    let steps_ended = std::time::Instant::now();
    drop(adapter);
    close_down(holder, holds_animations).await;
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
        debug_records,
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
    } else if url == "-" || url.starts_with("stdin://") {
        // Consumer pipes metro log lines to stdin (e.g.
        // `bun run metro-tail | smix run --metro-log-url -`).
        // Uses the same FileTailSubscriber but polls /dev/stdin.
        Some(smix_metro_log::FileTailSubscriber::start(
            std::path::PathBuf::from("/dev/stdin"),
            tail,
        ))
    } else {
        eprintln!(
            "WARN: --metro-log-url {url} not recognized (expected ws:// | wss:// | file:// | - | stdin://); metro tail not started"
        );
        None
    }
}

async fn close_down(holder: AppHolder, holds_animations: bool) {
    if holds_animations {
        crate::animations::put_back(holder.app()).await;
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
}

fn exit_code_of(
    args: &FlowArgs,
    junit: &mut Option<String>,
    result: Result<RunReport, RunError>,
    last_step: Option<usize>,
    interrupted_by: Option<&'static str>,
    debug_records: Vec<crate::StepDebugRecord>,
    timing: crate::RunTiming,
) -> u8 {
    // debug-output + json format handling. debug_output writes a
    // summary JSON at exit; format=Json emits the same to stdout.
    // Both work together (debug_output for the on-disk artifact,
    // format=Json for pipe consumption).
    if let Some(dir) = &args.debug_output
        && let Err(e) =
            write_debug_output(dir, args.flow.as_path(), &result, &debug_records, &timing)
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
                OutputFormat::Json => {
                    emit_json_success(&args.flow, &report, &debug_records, &timing)
                }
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
                    emit_json_failure(&args.flow, &e, last_step, &debug_records, &timing)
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

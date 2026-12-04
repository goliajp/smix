//! Running flows one after another on one device, with retries and crash attribution per attempt.

use crate::CliError;
use crate::cmd::run::RunOutputFormat;
use crate::fence;
use crate::hold_run_lease;
use crate::log_sources;
use crate::platform::RunPlatform;
use crate::platform::resolve_run_platform;
use crate::registry_path;
use crate::resolve_device;
use crate::run_device;
use crate::runner_target;
use crate::runner_target::project_key;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

use smix_driver::settle::Settle;

#[allow(
    clippy::too_many_arguments,
    reason = "each flag of `smix run` the segment reads"
)]
pub(crate) async fn run_sequential(
    flows: Vec<PathBuf>,
    device: Option<String>,
    bundle_id: Option<String>,
    runner_port: Option<u16>,
    no_launch: bool,
    animations: bool,
    platform: Option<RunPlatform>,
    apps_config: Option<PathBuf>,
    env: Vec<(String, String)>,
    debug_output: Option<PathBuf>,
    verbose: bool,
    format: RunOutputFormat,
    activate: bool,
    fail_fast: bool,
    retry: u32,
    await_signal: Option<String>,
    gate_signal: Option<String>,
    gate_signal_timeout_ms: u64,
    expect_log_clean: bool,
    metro_log_url: Option<String>,
    log_sources: log_sources::LogSources,
    fixture_registry: Option<PathBuf>,
    force_key_events: bool,
    give_up_when_still_ms: Option<u64>,
    no_fail_annotate: bool,
    settle: Option<Settle>,
    sw_auto_ocr: smix_capsule::runner::ResolvedSwitch,
    sw_ai_assertions: smix_capsule::runner::ResolvedSwitch,
    sw_assert_no_autorecord: smix_capsule::runner::ResolvedSwitch,
    sw_launch_reinstall: smix_capsule::runner::ResolvedSwitch,
    warn_if_env: impl Fn(&smix_capsule::runner::ResolvedSwitch, &str, &str),
) -> Result<ExitCode, CliError> {
    // The verbose flag sets SMIX_LOG=debug for this process
    // only. tracing_subscriber (initialized in whichever binary
    // set it up) will pick it up.
    if verbose && std::env::var_os("SMIX_LOG").is_none() {
        // SAFETY: process is single-threaded here (before any
        // adapter/sdk async setup). setting env is safe.
        unsafe { std::env::set_var("SMIX_LOG", "debug") };
    }
    // No --device: fall back to this project's default device —
    // the pointer `smix init` recorded, keyed by the project path,
    // in the machine store. Explicit --device wins; with no pointer
    // the old behaviour stands. Never "whatever is attached" — only
    // a device the project deliberately registered.
    let device = run_device::run_device_ref(device.as_deref(), || {
        let path = registry_path().map_err(|e| e.to_string());
        run_device::project_pointer(path, &project_key())
    })
    .map_err(CliError::Other)?;
    let udid = run_device::run_udid(device.as_deref(), |d| {
        resolve_device(d).map_err(|e| e.to_string())
    })
    .map_err(CliError::Other)?;
    fence::refuse_if_outside(udid.as_deref()).await?;
    // Announce the run before it starts, and hold the device for
    // as long as this command lasts — every flow, every retry.
    // Released when this binding goes out of scope.
    let _run_lease = hold_run_lease(udid.as_deref())?;
    // No placeholder default: run_flow resolves the app from the
    // flow's own appId when the flag is absent. The literal
    // com.example.app default here once made the quickstart form
    // undriveable. `attribution_bundle` below is best-effort for
    // .ips crash attribution only.
    let bundle = bundle_id.clone();
    // flag/env → the device's live runner → its registered
    // runnerPort → its platform's default
    let port = run_device::run_port(runner_port, || {
        device
            .as_deref()
            .map_or(Ok(None), runner_target::device_port)
    })
    .map_err(CliError::Other)?;
    // Read the platform from the device rather than an argument
    // that defaulted to iOS. A run with no --device has no kind
    // to read and keeps the old default; a --device the registry
    // classifies decides; a --device it cannot classify, with no
    // --platform, is an error rather than a silent iOS guess —
    // which is what sent an Android launchApp to simctl.
    let plat = match device.as_deref() {
        None => platform.unwrap_or(RunPlatform::Ios),
        Some(d) => match resolve_run_platform(platform, runner_target::known_device_kind(d)) {
            Ok(p) => p,
            Err(e) => return Err(CliError::Other(e)),
        },
    }
    .to_flow();
    let out_fmt = format.to_adapter();
    // The run path consumes all four switches. Warn once for any
    // sourced from a deprecated env var, then inject Some(value)
    // into every flow's FlowArgs below.
    warn_if_env(&sw_auto_ocr, "SMIX_AUTO_OCR_FALLBACK", "autoOcrFallback");
    warn_if_env(
        &sw_ai_assertions,
        "SMIX_ENABLE_AI_ASSERTIONS",
        "enableAiAssertions",
    );
    warn_if_env(
        &sw_assert_no_autorecord,
        "SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD",
        "assertScreenshotNoAutorecord",
    );
    warn_if_env(
        &sw_launch_reinstall,
        "SMIX_LAUNCH_FRESH_FORCE_REINSTALL",
        "launchFreshForceReinstall",
    );
    run_batch(
        flows,
        no_launch,
        animations,
        apps_config,
        env,
        debug_output,
        verbose,
        activate,
        fail_fast,
        retry,
        await_signal,
        gate_signal,
        gate_signal_timeout_ms,
        expect_log_clean,
        metro_log_url,
        log_sources,
        fixture_registry,
        force_key_events,
        give_up_when_still_ms,
        no_fail_annotate,
        settle,
        sw_auto_ocr,
        sw_ai_assertions,
        sw_assert_no_autorecord,
        sw_launch_reinstall,
        udid,
        bundle,
        port,
        plat,
        out_fmt,
    )
    .await
}

#[allow(
    clippy::too_many_arguments,
    reason = "each flag of `smix run` the segment reads"
)]
pub(crate) async fn run_batch(
    flows: Vec<PathBuf>,
    no_launch: bool,
    animations: bool,
    apps_config: Option<PathBuf>,
    env: Vec<(String, String)>,
    debug_output: Option<PathBuf>,
    verbose: bool,
    activate: bool,
    fail_fast: bool,
    retry: u32,
    await_signal: Option<String>,
    gate_signal: Option<String>,
    gate_signal_timeout_ms: u64,
    expect_log_clean: bool,
    metro_log_url: Option<String>,
    log_sources: log_sources::LogSources,
    fixture_registry: Option<PathBuf>,
    force_key_events: bool,
    give_up_when_still_ms: Option<u64>,
    no_fail_annotate: bool,
    settle: Option<Settle>,
    sw_auto_ocr: smix_capsule::runner::ResolvedSwitch,
    sw_ai_assertions: smix_capsule::runner::ResolvedSwitch,
    sw_assert_no_autorecord: smix_capsule::runner::ResolvedSwitch,
    sw_launch_reinstall: smix_capsule::runner::ResolvedSwitch,
    udid: Option<String>,
    bundle: Option<String>,
    port: u16,
    plat: smix_adapter_maestro::FlowPlatform,
    out_fmt: smix_adapter_maestro::OutputFormat,
) -> Result<ExitCode, CliError> {
    // Batch invocation. When N flows are listed, iterate;
    // exit = max(per-flow codes). Per-flow debug-output subdir
    // keyed by flow basename.
    let multi_flow = flows.len() > 1;
    let mut worst_exit: u8 = 0;
    // With `--format junit`, each flow's last attempt, printed as
    // one document once every flow has run.
    let mut junit_suites: Vec<String> = Vec::new();
    for (idx, flow_path) in flows.iter().enumerate() {
        // Per-flow debug-output subdir when running multiple
        // flows. Single-flow batches keep the raw dir for
        // backwards byte-compat.
        let per_flow_debug = per_flow_debug_output(&debug_output, multi_flow, flow_path);
        if multi_flow {
            eprintln!(
                "smix run: [{}/{}] {}",
                idx + 1,
                flows.len(),
                flow_path.display()
            );
        }
        // Per-flow retry loop + attempt attribution.
        // Retry only fires on non-zero exit. Each attempt records
        // status + errorClass (best-effort from exit code) + wallMs
        // + any new `.ips` for the target bundle appearing between
        // attempt start and end. `flow-attempts.json` persistence
        // + `smix diagnostic dump` overlay surface the attribution
        // table.
        let attribution_bundle: Option<String> = bundle.clone().or_else(|| {
            smix_adapter_maestro::parse_flow_file(flow_path)
                .ok()
                .map(|f| f.app_id)
                .filter(|a| !a.is_empty())
        });
        let max_attempts = retry.max(1);
        let mut attempts: Vec<smix_runner_wire::FlowAttempt> = Vec::new();
        let flow_name = flow_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| flow_path.display().to_string());
        let mut final_code: u8 = 1;
        let mut final_suite: Option<String> = None;
        for attempt_index in 0..max_attempts {
            if attempt_index > 0 {
                eprintln!("smix run: retry #{attempt_index} for flow {flow_name}");
            }
            let ips_before = ips_snapshot(attribution_bundle.as_deref());
            let started = std::time::Instant::now();
            let outcome = smix_adapter_maestro::run_flow_outcome(smix_adapter_maestro::FlowArgs {
                flow: flow_path.clone(),
                udid: udid.clone(),
                bundle_id: bundle.clone(),
                runner_port: port,
                animations,
                no_launch,
                platform: plat,
                apps_config: apps_config.clone(),
                env_vars: env.clone(),
                debug_output: per_flow_debug.clone(),
                verbose,
                format: out_fmt,
                auto_activate: activate,
                metro_log_url: metro_log_url.clone(),
                app_log: log_sources.app_log,
                log_files: log_sources.log_files.clone(),
                await_signal: await_signal.clone(),
                gate_signal: gate_signal.clone(),
                gate_signal_timeout_ms,
                expect_log_clean,
                fixture_registry: fixture_registry.clone(),
                force_key_events,
                settle,
                give_up_when_still: give_up_when_still_ms.map(std::time::Duration::from_millis),
                no_fail_annotate,
                auto_ocr_fallback: Some(sw_auto_ocr.value),
                ai_assertions: Some(sw_ai_assertions.value),
                assert_screenshot_no_autorecord: Some(sw_assert_no_autorecord.value),
                launch_fresh_force_reinstall: Some(sw_launch_reinstall.value),
            })
            .await;
            let code = outcome.code;
            final_suite = outcome.junit;
            let wall_ms = started.elapsed().as_millis() as u64;
            let ips_after = ips_snapshot(attribution_bundle.as_deref());
            let new_ips: Option<String> =
                ips_after.iter().find(|p| !ips_before.contains(*p)).cloned();
            // The adapter's real exit-code table (entry.rs
            // run_error_to_exit): 2 parse, 3 expectation/SDK,
            // 4 unknown verb, 5 cycle/IO, 6 unreachable. The old
            // mapping here invented 1=expectation and 2=timeout,
            // so parse errors were attributed as timeouts and
            // real expectation failures as bare EXIT_3.
            let (status, error_class) = attempt_status(code);
            let mut a = smix_runner_wire::FlowAttempt::default();
            a.attempt_index = attempt_index;
            a.status = status;
            a.error_class = error_class;
            a.ips_generated = new_ips;
            a.wall_ms = wall_ms;
            attempts.push(a);
            final_code = code;
            if code == 0 {
                break;
            }
        }
        record_attempts(flow_name, &attempts);
        worst_exit = worst_exit.max(final_code);
        junit_suites.extend(final_suite);
        if fail_fast && final_code != 0 {
            eprintln!(
                "smix run: --fail-fast — aborting batch on first failure (exit={final_code})"
            );
            break;
        }
    }
    if !junit_suites.is_empty() {
        println!("{}", smix_adapter_maestro::junit_document(&junit_suites));
    }
    Ok(ExitCode::from(worst_exit))
}

pub(crate) fn per_flow_debug_output(
    debug_output: &Option<PathBuf>,
    multi_flow: bool,
    flow_path: &Path,
) -> Option<PathBuf> {
    debug_output.as_ref().map(|d| {
        if multi_flow {
            let stem = flow_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("flow")
                .to_string();
            d.join(stem)
        } else {
            d.clone()
        }
    })
}

pub(crate) fn attempt_status(code: u8) -> (String, Option<String>) {
    match code {
        0 => ("ok".to_string(), None),
        2 => ("error".to_string(), Some("PARSE_ERROR".to_string())),
        3 => ("error".to_string(), Some("EXPECTATION_FAILURE".to_string())),
        4 => ("error".to_string(), Some("UNKNOWN_VERB".to_string())),
        5 => ("error".to_string(), Some("FLOW_IO_ERROR".to_string())),
        6 => ("error".to_string(), Some("RUNNER_UNREACHABLE".to_string())),
        130 | 143 => ("interrupted".to_string(), Some("SIGNAL".to_string())),
        n => ("error".to_string(), Some(format!("EXIT_{n}"))),
    }
}

// Persist per-flow attempts so `smix diagnostic dump`
// (later, separate process) can render the attribution.
// Wire type doesn't implement the trait; convert to local
// shape here (thin adapter).
pub(crate) fn record_attempts(flow_name: String, attempts: &[smix_runner_wire::FlowAttempt]) {
    struct AttemptView<'a>(&'a smix_runner_wire::FlowAttempt);
    impl<'a> smix_simctl::FlowAttemptShape for AttemptView<'a> {
        fn attempt_index(&self) -> u32 {
            self.0.attempt_index
        }
        fn status(&self) -> &str {
            &self.0.status
        }
        fn error_class(&self) -> Option<&str> {
            self.0.error_class.as_deref()
        }
        fn ips_generated(&self) -> Option<&str> {
            self.0.ips_generated.as_deref()
        }
        fn wall_ms(&self) -> u64 {
            self.0.wall_ms
        }
    }
    let views: Vec<AttemptView> = attempts.iter().map(AttemptView).collect();
    smix_simctl::record_flow_attempts(&flow_name, &views);
}

/// Snapshot the current set of `.ips` filenames under
/// `~/Library/Logs/DiagnosticReports/` matching the target bundle id
/// (or every `.ips` entry when `bundle_id` is None).
/// Used before / after each flow attempt so retry attribution can
/// diff the sets and attribute any new `.ips` to the attempt that
/// generated it.
///
/// Best-effort: returns empty on unreadable directory. Cost per call:
/// a single readdir + up to ~30 filename comparisons on a typical
/// developer machine.
pub(crate) fn ips_snapshot(bundle_id: Option<&str>) -> std::collections::HashSet<String> {
    let mut set: std::collections::HashSet<String> = Default::default();
    let Some(home) = std::env::var_os("HOME") else {
        return set;
    };
    let dir = std::path::PathBuf::from(home).join("Library/Logs/DiagnosticReports");
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return set;
    };
    // Match logic: when `bundle_id` is set, look for the last
    // component after the final `.` — bundle-id-shaped names
    // (com.foo.bar) match against the .ips filename prefix in
    // heuristic-match mode. When None, include EVERY `.ips` file:
    // callers use this snapshot as a before/after diff around a flow
    // run, so time-bounding does the relevance filtering — any crash
    // report that appears during the flow window is a candidate
    // regardless of process name.
    let bundle_leaf = bundle_id
        .and_then(|b| b.rsplit('.').next())
        .map(|s| s.to_lowercase());
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".ips") {
            continue;
        }
        let interesting = match &bundle_leaf {
            Some(leaf) => name.contains(leaf),
            None => true,
        };
        if interesting {
            set.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    set
}

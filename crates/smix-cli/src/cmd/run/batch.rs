//! Running flows one after another on one device, with retries and crash attribution per attempt.

use super::attribution::{ips_snapshot, record_attempts};
use super::before;
use crate::CliError;
use crate::fence;
use crate::hold_run_lease;
use crate::log_sources;
use crate::metro_config::MetroLog;
use crate::platform::RunPlatform;
use crate::registry_path;
use crate::resolve_device;
use crate::run_device;
use crate::runner_target;
use crate::runner_target::project_key;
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
    out_fmt: smix_adapter_maestro::OutputFormat,
    activate: bool,
    fail_fast: bool,
    retry: u32,
    await_signal: Option<String>,
    gate_signal: Option<String>,
    gate_signal_timeout_ms: u64,
    expect_log_clean: bool,
    metro: MetroLog,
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
    // before the first adb or simctl, which would read the caller's pipe
    if metro.url.as_deref().is_some_and(log_sources::is_own_input) {
        smix_metro_log::stdin::take();
    }
    // The verbose flag sets SMIX_LOG=debug for this process
    // only. tracing_subscriber (initialized in whichever binary
    // set it up) will pick it up.
    if verbose && std::env::var_os("SMIX_LOG").is_none() {
        // SAFETY: process is single-threaded here (before any
        // adapter/sdk async setup). setting env is safe.
        unsafe { std::env::set_var("SMIX_LOG", "debug") };
    }
    // No --device: fall back to this project's default device —
    // the pointer `smix sim register` recorded, keyed by the project path,
    // in the machine store. Explicit --device wins; with no pointer
    // the old behaviour stands. Never "whatever is attached" — only
    // a device the project deliberately registered, and never a
    // physical one.
    let device = run_device::run_device_ref(device.as_deref(), || {
        let pointer = run_device::project_pointer(registry_path(), &project_key())?;
        run_device::default_device(pointer, |alias| {
            crate::lookup_registered(alias).map(|sim| sim.kind)
        })
    })?;
    let udid = run_device::run_udid(device.as_deref(), resolve_device)?;
    log_sources.refuse_for(device.as_deref())?;
    crate::log_sources::refuse_metro_file(&metro)?;
    fence::refuse_if_outside(udid.as_deref()).await?;
    before::refuse_without_opt_in(&flows, udid.as_deref(), [&sw_auto_ocr, &sw_ai_assertions])?;
    // Announce the run, and hold the device for as long as this command
    // lasts (every flow, every retry) until this binding goes out of scope.
    let _run_lease = hold_run_lease(udid.as_deref())?;
    // No placeholder default: run_flow resolves the app from the
    // flow's own appId when the flag is absent. The literal
    // com.example.app default here once made the quickstart form
    // undriveable. `attribution_bundle` below is best-effort for
    // .ips crash attribution only.
    let bundle = bundle_id.clone();
    let (port, platform) =
        runner_target::runner_dial_target(runner_port, device.as_deref(), platform)?;
    let plat = match platform {
        smix_driver::Platform::Ios => smix_adapter_maestro::FlowPlatform::Ios,
        smix_driver::Platform::Android => smix_adapter_maestro::FlowPlatform::Android,
    };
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
        metro,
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
    metro: MetroLog,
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
    // With `--junit`, each flow's last attempt, printed as one document
    // once every flow has run.
    let mut junit_suites: Vec<String> = Vec::new();
    // with `--json` the adapter prints an object a flow, each on its line
    let answers = out_fmt == smix_adapter_maestro::OutputFormat::Json;
    if answers {
        crate::outcome::stream();
    }
    for (idx, flow_path) in flows.iter().enumerate() {
        // Per-flow debug-output subdir when running multiple
        // flows. Single-flow batches keep the raw dir for
        // backwards byte-compat.
        let per_flow_debug = before::per_flow_debug_output(&debug_output, multi_flow, flow_path);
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
        // status + errorClass (from the exit code and where it stopped) + wallMs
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
        let mut ends_the_batch = false;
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
                metro_log_url: metro.url.clone(),
                metro_log_allowlist: metro.allowlist.clone(),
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
            if outcome.reported_json {
                crate::outcome::answered();
            }
            let code = outcome.code;
            ends_the_batch = super::attempt::ends_the_batch(&outcome);
            final_suite = outcome.junit;
            let wall_ms = started.elapsed().as_millis() as u64;
            let ips_after = ips_snapshot(attribution_bundle.as_deref());
            let new_ips: Option<String> =
                ips_after.iter().find(|p| !ips_before.contains(*p)).cloned();
            let (status, error_class) =
                super::attempt::status(code, outcome.stopped, outcome.unregistered.as_ref());
            let mut a = smix_runner_wire::FlowAttempt::default();
            a.attempt_index = attempt_index;
            a.status = status;
            a.error_class = error_class;
            a.ips_generated = new_ips;
            a.wall_ms = wall_ms;
            attempts.push(a);
            final_code = code;
            if code == 0 || ends_the_batch {
                break;
            }
        }
        record_attempts(flow_name, &attempts);
        worst_exit = worst_exit.max(final_code);
        junit_suites.extend(final_suite);
        if ends_the_batch {
            let rest = &flows[idx + 1..];
            if !rest.is_empty() {
                // the flow before may have passed; the command did not do its work
                worst_exit = worst_exit.max(1);
            }
            let why = super::not_run::Because::TheDevice;
            super::not_run::answer(rest, flow_path, why, out_fmt, &mut junit_suites);
            break;
        }
        if fail_fast && final_code != 0 {
            eprintln!(
                "smix run: --fail-fast — aborting batch on first failure (exit={final_code})"
            );
            let rest = &flows[idx + 1..];
            let why = super::not_run::Because::FailFast;
            super::not_run::answer(rest, flow_path, why, out_fmt, &mut junit_suites);
            break;
        }
    }
    if !junit_suites.is_empty() {
        println!("{}", smix_adapter_maestro::junit_document(&junit_suites));
    }
    Ok(ExitCode::from(worst_exit))
}

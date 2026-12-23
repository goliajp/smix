//! The run family: run flow files.

mod attempt;
mod attribution;
mod batch;
mod before;
mod fanout;
mod not_run;

use crate::CliError;
use crate::RunArgs;
use crate::metro_config::MetroLog;
use crate::parallel;
use crate::settle_flags::settle_from_flags;
use batch::run_sequential;
use fanout::{run_nodes, run_parallel};
use smix_adapter_maestro::OutputFormat;
use std::path::PathBuf;
use std::process::ExitCode;

pub(crate) async fn run(
    RunArgs {
        flows,
        device,
        also_device,
        parallel,
        nodes,
        app: bundle_id,
        animations,
        runner_port,
        no_launch,
        platform,
        apps_config,
        env,
        debug_output,
        verbose,
        json,
        junit,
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
        settle_max_ms,
        settle_frames,
        give_up_when_still_ms,
        no_fail_annotate,
        check,
    }: RunArgs,
) -> Result<ExitCode, CliError> {
    let env: Vec<_> = env.into_iter().map(|(k, v)| (k, v.0)).collect();
    let settle = settle_from_flags(settle_max_ms, settle_frames);
    let format = match (json, junit) {
        (true, _) => OutputFormat::Json,
        (false, true) => OutputFormat::Junit,
        (false, false) => OutputFormat::Human,
    };
    // v2 break #3: resolve the four behavior switches once, here
    // at the CLI edge. Priority: `.smix/config.yaml switches.*` >
    // `SMIX_*` env > default(false). This resolver is the ONLY
    // place these four env names carry weight on the `smix run` /
    // `--check` path; reading one (env source) earns a named
    // deprecation warn. The resolved values are injected into the
    // parser (via FlowArgs → thread-local override) and the sdk
    // (via FlowArgs → App builder) — parser/sdk keep their own env
    // reads solely as the non-CLI fallback.
    let switches = smix_capsule::runner::load_switches();
    let sw_auto_ocr =
        smix_capsule::runner::resolve_switch(switches.auto_ocr_fallback, "SMIX_AUTO_OCR_FALLBACK");
    let sw_ai_assertions = smix_capsule::runner::resolve_switch(
        switches.enable_ai_assertions,
        "SMIX_ENABLE_AI_ASSERTIONS",
    );
    let sw_assert_no_autorecord = smix_capsule::runner::resolve_switch(
        switches.assert_screenshot_no_autorecord,
        "SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD",
    );
    let sw_launch_reinstall = smix_capsule::runner::resolve_switch(
        switches.launch_fresh_force_reinstall,
        "SMIX_LAUNCH_FRESH_FORCE_REINSTALL",
    );
    let warn_if_env = |r: &smix_capsule::runner::ResolvedSwitch, env_name: &str, key: &str| {
        if r.source == smix_capsule::runner::SwitchSource::Env {
            eprintln!("warning: {env_name} is deprecated; use .smix/config.yaml switches.{key}");
        }
    };
    if check {
        return run_check(flows, sw_auto_ocr, sw_ai_assertions, warn_if_env).await;
    }
    let answered: &[PathBuf] = if json { &flows } else { &[] };
    let metro = match MetroLog::resolve(metro_log_url) {
        Ok(metro) => metro,
        Err(why) => return Ok(metro_refused(answered, &format!("smix run: {why}"))),
    };

    // Federation lane: shard the flows across the roster yaml's nodes.
    // Devices come from the roster (`--nodes` conflicts with `--device`,
    // `--also-device`, `--parallel`); leaves run remotely under `--json`; the
    // merged report is one JSON document on stdout, exit the worst of nodes.
    // Sync/rebuild never happen here: the readiness gate only judges (repair
    // is the sync script's job); a red gate fast-fails before anything fans out.
    if let Some(nodes_path) = &nodes {
        return run_nodes(
            flows,
            bundle_id,
            no_launch,
            animations,
            platform,
            apps_config,
            env,
            debug_output,
            verbose,
            activate,
            fail_fast,
            retry,
            junit,
            log_sources,
            metro,
            nodes_path,
        )
        .await;
    }

    // Parallel multi-sim. Shard the flows across `--device` +
    // `--also-device`, each shard a child `smix run` pinned to
    // one sim — so a shard reuses the sequential single-sim path
    // verbatim rather than re-implementing it concurrently. Only
    // when >1 sim is actually in play; `--parallel 1` (default)
    // or a single device falls through to the path below,
    // byte-identical.
    let all_devices: Vec<String> = device
        .iter()
        .cloned()
        .chain(also_device.iter().cloned())
        .collect();
    let sim_count = parallel::effective_sim_count(parallel, all_devices.len());
    if sim_count > 1 && junit {
        // unreachable with --json while clap refuses it beside --junit
        crate::outcome::failure::say(
            smix_error::Cause::Flow,
            "error: smix run --parallel --junit: each device's run would print an XML \
             document of its own; use --json, which prints one object a flow, or run \
             without --parallel",
        );
        return Ok(ExitCode::from(2));
    }
    if sim_count > 1 {
        return run_parallel(
            flows,
            bundle_id,
            no_launch,
            animations,
            platform,
            apps_config,
            env,
            debug_output,
            verbose,
            activate,
            fail_fast,
            retry,
            log_sources,
            metro,
            all_devices,
            sim_count,
        )
        .await;
    }

    let asked = if json { flows.clone() } else { Vec::new() };
    let ran = run_sequential(
        flows,
        device,
        bundle_id,
        runner_port,
        no_launch,
        animations,
        platform,
        apps_config,
        env,
        debug_output,
        verbose,
        format,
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
        warn_if_env,
    )
    .await;
    if let Err(e) = &ran {
        answer_unstarted(&asked, &e.to_string(), e.whose());
    }
    ran
}

/// A Metro log source refused before the first flow, said once, or once for
/// each of the flows that `--json` answers for.
pub(crate) fn metro_refused(answered: &[PathBuf], why: &str) -> ExitCode {
    if answered.is_empty() {
        crate::outcome::failure::say(smix_error::Cause::Flow, &format!("error: {why}"));
    } else {
        eprintln!("error: {why}");
        answer_unstarted(answered, why, smix_error::Cause::Flow);
    }
    ExitCode::from(2)
}

/// With `--json`, answer for flows that were refused before any of them
/// started (no such device, the device held by someone else): the reader
/// gets one object for each flow it asked for, as it does when they run.
fn answer_unstarted(flows: &[PathBuf], why: &str, cause: smix_error::Cause) {
    for flow in flows {
        let said = smix_adapter_maestro::unstarted_report(flow, why, cause);
        crate::outcome::print_line(&said);
    }
    if !flows.is_empty() {
        crate::outcome::answered();
    }
}

/// [`answer_unstarted`] for a command refused before it was dispatched.
pub(crate) fn refused_before_dispatch(cmd: &crate::Cmd, why: &str) {
    if let crate::Cmd::Run(args) = cmd
        && args.json
        && !args.check
    {
        // a scope this machine records refused it, or could not be read
        answer_unstarted(&args.flows, why, smix_error::Cause::Host);
    }
}

async fn run_check(
    flows: Vec<PathBuf>,
    sw_auto_ocr: smix_capsule::runner::ResolvedSwitch,
    sw_ai_assertions: smix_capsule::runner::ResolvedSwitch,
    warn_if_env: impl Fn(&smix_capsule::runner::ResolvedSwitch, &str, &str),
) -> Result<ExitCode, CliError> {
    // `--check` only parses, so only the two parse-time
    // switches matter here. Warn for those, then pin them on
    // the parser override seam right before parse_flow_yaml —
    // synchronous, no tokio, so no thread-migration concern.
    warn_if_env(&sw_auto_ocr, "SMIX_AUTO_OCR_FALLBACK", "autoOcrFallback");
    warn_if_env(
        &sw_ai_assertions,
        "SMIX_ENABLE_AI_ASSERTIONS",
        "enableAiAssertions",
    );
    smix_adapter_maestro::set_auto_ocr_fallback_override(Some(sw_auto_ocr.value));
    smix_adapter_maestro::set_ai_assertions_override(Some(sw_ai_assertions.value));
    // Invoked via either `--check` or its `--dry-run`
    // alias; render prefix neutrally so the output reads
    // correctly for both.
    let mut fail = 0u8;
    let mut first: Option<String> = None;
    let mut step_total: usize = 0;
    for flow_path in &flows {
        match std::fs::read_to_string(flow_path) {
            Ok(yaml) => match smix_adapter_maestro::parse_flow_yaml(&yaml) {
                Ok(flow) => {
                    let n = flow.steps.len();
                    step_total += n;
                    eprintln!(
                        "smix run: parse OK  {} ({n} step{})",
                        flow_path.display(),
                        if n == 1 { "" } else { "s" },
                    );
                }
                Err(e) => {
                    let said = format!("smix run: parse FAIL {}: {e}", flow_path.display());
                    eprintln!("{said}");
                    first.get_or_insert(said);
                    fail = fail.max(smix_adapter_maestro::parse_error_exit(&e));
                }
            },
            Err(e) => {
                let said = format!("smix run: parse FAIL {}: read: {e}", flow_path.display());
                eprintln!("{said}");
                first.get_or_insert(said);
                fail = fail.max(1);
            }
        }
    }
    // a flow the caller named that is not there or does not parse
    if let Some(said) = first {
        crate::outcome::Failure::said(
            smix_error::Cause::Flow,
            smix_error::FailureCode::DriverError,
            said,
        )
        .print();
    }
    if fail == 0 {
        eprintln!(
            "smix run: parse OK — {} flow{}, {step_total} total step{}",
            flows.len(),
            if flows.len() == 1 { "" } else { "s" },
            if step_total == 1 { "" } else { "s" },
        );
    }
    Ok(std::process::ExitCode::from(fail))
}

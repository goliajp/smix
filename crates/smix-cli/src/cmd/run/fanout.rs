//! Running flows on more than one device: across the nodes of a roster, or across local devices in parallel.

use crate::CliError;
use crate::federation;
use crate::log_sources::LogSources;
use crate::parallel;
use crate::platform::RunPlatform;
use smix_error::Cause;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

#[allow(
    clippy::too_many_arguments,
    reason = "each flag of `smix run` the segment reads"
)]
pub(crate) async fn run_nodes(
    flows: Vec<PathBuf>,
    bundle_id: Option<String>,
    no_launch: bool,
    animations: bool,
    platform: Option<RunPlatform>,
    apps_config: Option<PathBuf>,
    env: Vec<(String, String)>,
    debug_output: Option<PathBuf>,
    verbose: bool,
    activate: bool,
    fail_fast: bool,
    retry: u32,
    junit: bool,
    log_sources: LogSources,
    metro_log_url: Option<String>,
    nodes_path: &Path,
) -> Result<ExitCode, CliError> {
    if let Some(why) = metro_log_url.as_deref().and_then(metro_not_for_nodes) {
        crate::outcome::failure::say(Cause::Flow, &format!("error: smix run --nodes {why}"));
        return Ok(ExitCode::from(2));
    }
    if !log_sources.log_files.is_empty() {
        // a usage error: the file is on this machine and every leaf runs on another
        crate::outcome::failure::say(
            Cause::Flow,
            "error: smix run --nodes --log-file: the file is tailed by the run that reads \
             it, and with --nodes every flow runs on another machine, where this path names \
             nothing of this machine's; run the flows here to tail it, or without --log-file",
        );
        return Ok(ExitCode::from(2));
    }
    let yaml = std::fs::read_to_string(nodes_path)
        .map_err(|e| said(Cause::Flow, format!("read {}: {e}", nodes_path.display())))?;
    // every way a roster does not parse is in the caller's file
    let node_specs =
        federation::parse_nodes(&yaml).map_err(|e| said(Cause::Flow, e.to_string()))?;
    // Flow paths are repo-relative and must exist on every
    // node at the same path; the scheduler repo is the
    // authority, so a flow missing here fails fast before
    // any ssh is dialed.
    for flow in &flows {
        if !flow.is_file() {
            return Err(said(
                Cause::Flow,
                format!(
                    "flow not found locally: {} — flow paths are repo-relative \
                 and must exist on every node (scheduler repo is the authority)",
                    flow.display()
                ),
            ));
        }
    }
    // Same CLI-sourced passthrough set as the parallel lane,
    // except `--debug-output`: the remote leaves stage their
    // artifacts under the fixed per-repo dir and the user's
    // directory is the local rsync-pull target instead.
    // Every token is shell-quoted — passthrough rides the
    // remote command string verbatim.
    let mut passthrough: Vec<String> = Vec::new();
    if let Some(b) = &bundle_id {
        passthrough.push("--app".into());
        passthrough.push(b.clone());
    }
    if no_launch {
        passthrough.push("--no-launch".into());
    }
    if animations {
        passthrough.push("--animations".into());
    }
    if activate {
        passthrough.push("--activate".into());
    }
    if verbose {
        passthrough.push("--verbose".into());
    }
    if fail_fast {
        passthrough.push("--fail-fast".into());
    }
    if retry != 1 {
        passthrough.push("--retry".into());
        passthrough.push(retry.to_string());
    }
    // Forward --platform only when it was given. Left out,
    // each node reads it from its own --device, the same way
    // the single-machine path does — forwarding a guessed
    // default would override that inference downstream.
    if let Some(p) = platform {
        passthrough.push("--platform".into());
        passthrough.push(
            match p {
                RunPlatform::Ios => "ios",
                RunPlatform::Android => "android",
            }
            .into(),
        );
    }
    if let Some(a) = &apps_config {
        passthrough.push("--apps-config".into());
        passthrough.push(a.display().to_string());
    }
    if debug_output.is_some() {
        passthrough.push("--debug-output".into());
        passthrough.push(federation::FED_ARTIFACT_DIR.into());
    }
    let (flags, by_name) = env_flags(&env);
    passthrough.extend(flags);
    // what a node reads by name goes on ssh's standard input, not its line
    let sent = crate::values_ahead::Sent::of(by_name)
        .map_err(|why| said(Cause::Flow, format!("smix run --nodes --env: {why}")))?;
    passthrough.extend(log_sources.flags());
    passthrough.extend(metro_flags(metro_log_url));
    let passthrough: Vec<String> = passthrough
        .iter()
        .map(|t| federation::shell_quote(t))
        .collect();
    let flow_strs: Vec<String> = flows.iter().map(|p| p.display().to_string()).collect();
    let slots = federation::expand_slots(&node_specs);
    let assignments = federation::assign_flows(flow_strs.len(), &slots);
    if junit {
        let merged = federation::run_federation_junit(
            &node_specs,
            &assignments,
            &flow_strs,
            (&passthrough, &sent),
            debug_output.as_deref(),
        )
        .map_err(not_merged)?;
        print!("{}", merged.document);
        return Ok(ExitCode::from(merged.aggregate_exit));
    }
    let merged = federation::run_federation(
        &node_specs,
        &assignments,
        &flow_strs,
        (&passthrough, &sent),
        debug_output.as_deref(),
    )
    .map_err(not_merged)?;
    if crate::outcome::json() {
        match merged.cause() {
            None => crate::outcome::print_read(true, &merged),
            Some(cause) => crate::outcome::print_failed_read(cause, &merged),
        }
    }
    let doc = serde_json::to_string(&merged)
        .map_err(|e| said(Cause::Smix, format!("serialize merged report: {e}")))?;
    println!("{doc}");
    Ok(std::process::ExitCode::from(merged.aggregate_exit))
}

#[allow(
    clippy::too_many_arguments,
    reason = "each flag of `smix run` the segment reads"
)]
pub(crate) async fn run_parallel(
    flows: Vec<PathBuf>,
    bundle_id: Option<String>,
    no_launch: bool,
    animations: bool,
    platform: Option<RunPlatform>,
    apps_config: Option<PathBuf>,
    env: Vec<(String, String)>,
    debug_output: Option<PathBuf>,
    verbose: bool,
    activate: bool,
    fail_fast: bool,
    retry: u32,
    log_sources: LogSources,
    metro_log_url: Option<String>,
    all_devices: Vec<String>,
    sim_count: usize,
) -> Result<ExitCode, CliError> {
    if metro_log_url
        .as_deref()
        .is_some_and(crate::log_sources::is_own_input)
    {
        crate::outcome::failure::say(
            Cause::Flow,
            "error: smix run --parallel --metro-log-url -: each device's run is a process of \
             its own, and what one of them reads of this command's input the others do not \
             get; write the log to a file and give --metro-log-url file://<path>, which every \
             one of them tails",
        );
        return Ok(ExitCode::from(2));
    }
    let devices = &all_devices[..sim_count];
    let flow_strs: Vec<String> = flows.iter().map(|p| p.display().to_string()).collect();
    let buckets = parallel::shard_flows(flow_strs.len(), sim_count);
    let shards: Vec<(String, Vec<String>)> = buckets
        .iter()
        .enumerate()
        .map(|(i, idxs)| {
            (
                devices[i].clone(),
                idxs.iter().map(|&j| flow_strs[j].clone()).collect(),
            )
        })
        .collect();
    // CLI-sourced flags a child needs; behaviour switches and
    // the flow's own appId are inherited via config/env and
    // yaml. runner_port is per-sim (skipped → each child
    // resolves its own); await/gate signals are batch
    // coordination, not per-shard; --parallel/--also-device
    // never recurse.
    let mut passthrough: Vec<String> = Vec::new();
    if let Some(b) = &bundle_id {
        passthrough.push("--app".into());
        passthrough.push(b.clone());
    }
    if no_launch {
        passthrough.push("--no-launch".into());
    }
    if animations {
        passthrough.push("--animations".into());
    }
    if activate {
        passthrough.push("--activate".into());
    }
    if verbose {
        passthrough.push("--verbose".into());
    }
    if fail_fast {
        passthrough.push("--fail-fast".into());
    }
    if retry != 1 {
        passthrough.push("--retry".into());
        passthrough.push(retry.to_string());
    }
    // Forward --platform only when it was given. Left out,
    // each node reads it from its own --device, the same way
    // the single-machine path does — forwarding a guessed
    // default would override that inference downstream.
    if let Some(p) = platform {
        passthrough.push("--platform".into());
        passthrough.push(
            match p {
                RunPlatform::Ios => "ios",
                RunPlatform::Android => "android",
            }
            .into(),
        );
    }
    if let Some(a) = &apps_config {
        passthrough.push("--apps-config".into());
        passthrough.push(a.display().to_string());
    }
    if let Some(d) = &debug_output {
        passthrough.push("--debug-output".into());
        passthrough.push(d.display().to_string());
    }
    // a child inherits this process's variables, so one read by name
    // stays by name
    passthrough.extend(env_flags(&env).0);
    // each child reads its own device's app log, flow by flow, and
    // refuses a device it cannot read before it runs
    passthrough.extend(log_sources.flags());
    passthrough.extend(metro_flags(metro_log_url));
    // each child answers for its flows, one object a line, and this
    // process hands the lines on: it adds no object of its own
    let json = crate::outcome::json();
    if json {
        passthrough.push("--json".into());
        crate::outcome::answered();
    }
    let exe = std::env::current_exe()
        .map_err(|e| CliError::host(format!("cannot find smix binary: {e}")))?;
    let code = parallel::run_parallel(&exe, &shards, &passthrough, json);
    Ok(std::process::ExitCode::from(code))
}

/// Why the source `url` names is not there for a run on another machine.
fn metro_not_for_nodes(url: &str) -> Option<&'static str> {
    if crate::log_sources::is_own_input(url) {
        Some(
            "--metro-log-url -: what is piped into this command is not sent to the nodes, \
             where every flow runs; run the flows here to read it",
        )
    } else if url.starts_with("file://") {
        Some(
            "--metro-log-url file://: the file is tailed by the run that reads it, and with \
             --nodes every flow runs on another machine, where this path names nothing of \
             this machine's; run the flows here to tail it",
        )
    } else {
        None
    }
}

fn metro_flags(url: Option<String>) -> Vec<String> {
    url.map_or_else(Vec::new, |url| vec!["--metro-log-url".into(), url])
}

/// `--env` for a run started from this one. A value this process holds
/// under the same name, as a bare `--env KEY` gives it, is passed as
/// `--env KEY`, and returned with its name for a run on another machine to
/// be sent; a value typed on the line as `KEY=VALUE` is passed as typed.
fn env_flags(env: &[(String, String)]) -> (Vec<String>, Vec<(String, std::ffi::OsString)>) {
    let mut flags = Vec::new();
    let mut by_name = Vec::new();
    for (k, v) in env {
        flags.push("--env".to_owned());
        match std::env::var_os(k) {
            Some(own) if own == v.as_str() => {
                flags.push(k.clone());
                by_name.push((k.clone(), own));
            }
            _ => flags.push(format!("{k}={v}")),
        }
    }
    (flags, by_name)
}

fn said(cause: Cause, said: String) -> CliError {
    CliError::said(cause, said)
}

/// Whose failure a run across machines that gave no merged report is.
fn not_merged(e: federation::FederationRunError) -> CliError {
    use federation::FederationRunError as E;
    let cause = match &e {
        // a machine that did not pass its check or could not be reached,
        // an ssh that did not start, a copy from a node that failed
        E::Gate { .. } | E::Spawn { .. } | E::ArtifactPull { .. } => Cause::Host,
        // a node's smix printed what this one is written to read and cannot
        E::Report(_) => Cause::Smix,
    };
    CliError::said(cause, e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child started for `--parallel` inherits this process's variables,
    /// and a run on a node is sent them on ssh's input: a value read by
    /// name stays a name on the line; one typed on the line stays typed.
    #[test]
    fn a_value_read_by_name_goes_by_its_name() {
        let path = std::env::var("PATH").expect("PATH is set in tests");
        let env = [
            ("PATH".to_owned(), path.clone()),
            ("QA_TYPED".to_owned(), "typed".to_owned()),
        ];
        let (flags, by_name) = env_flags(&env);
        assert_eq!(flags, ["--env", "PATH", "--env", "QA_TYPED=typed"]);
        assert!(!flags.iter().any(|f| f.contains(&path)), "{flags:?}");
        assert_eq!(by_name, [("PATH".to_owned(), path.into())]);
    }
}

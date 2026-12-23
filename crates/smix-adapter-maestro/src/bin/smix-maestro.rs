//! `smix-maestro` — legacy adapter binary.
//!
//! Backward-compat shim that exposes the lib's [`run_flow_from`] under the
//! historical `smix-maestro test ...` CLI. Kept around so existing CI
//! scripts (those that shell out to `maestro test` and aliased to
//! `smix-maestro test`) keep working without code change.
//!
//! New code should use `smix run` (in the user-facing `smix` binary)
//! instead. That command calls the same flow entry directly
//! — no proc spawn, no surface duplication.

use clap::{Parser, Subcommand, ValueEnum};
use smix_adapter_maestro::{FlowArgs, FlowPlatform, FrontEnd, run_flow_from};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "smix-maestro",
    about = "flow-execution adapter — use `smix run` instead",
    version,
    long_about = "\
smix-maestro is the flow-execution adapter that backs the user-facing \
`smix run` subcommand. It exists as a separate binary for historical \
reasons (a Maestro-format yaml compatibility shim, useful for CI scripts \
that already shell out to `maestro test`). New code should use `smix run` \
instead — it is the canonical user-facing surface for executing flow yaml \
on smix.

User-facing equivalent:
  smix-maestro test --udid <UDID> flow.yaml
  ⇨ smix run --device <DEVICE> flow.yaml
"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Cmd {
    /// Run a flow YAML file (legacy alias for `smix run`).
    Test {
        /// Path to the flow yaml file.
        flow: PathBuf,
        /// Device UDID or registry alias.
        #[arg(long, env = "SMIX_UDID")]
        udid: Option<String>,
        /// Bundle id of the app under test. Absent = the flow's own
        /// `appId:` header.
        #[arg(long, env = "SMIX_BUNDLE_ID")]
        bundle_id: Option<String>,
        /// Runner HTTP port. Defaults to SMIX_RUNNER_PORT, the live or registered port, then the platform default.
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
        runner_port: Option<u16>,
        /// Skip the initial foreground call.
        #[arg(long, default_value_t = false)]
        no_launch: bool,
        /// Target platform.
        #[arg(long, value_enum, env = "SMIX_PLATFORM")]
        platform: Option<CliPlatform>,
        /// Path to smix-apps.yaml cross-platform resolver.
        #[arg(long, env = "SMIX_APPS_CONFIG")]
        apps_config: Option<PathBuf>,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CliPlatform {
    Ios,
    Android,
}

impl CliPlatform {
    fn to_target(self) -> smix_target::Platform {
        match self {
            Self::Ios => smix_target::Platform::Ios,
            Self::Android => smix_target::Platform::Android,
        }
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Test {
            flow,
            udid,
            bundle_id,
            runner_port,
            no_launch,
            platform,
            apps_config,
        } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(err) => {
                    eprintln!("cannot read the working directory: {err}");
                    return ExitCode::FAILURE;
                }
            };
            let host = smix_target::Host::open(&cwd);
            let ask = smix_target::Ask {
                device: udid.as_deref(),
                port: runner_port,
                env_port: None,
                platform: platform.map(CliPlatform::to_target),
            };
            let ask = match ask.with_process_env() {
                Ok(ask) => ask,
                Err(err) => {
                    eprintln!("{err}");
                    return ExitCode::from(2);
                }
            };
            let target = match host.target(&ask) {
                Ok(target) => target,
                Err(err) => {
                    eprintln!("{err}");
                    return ExitCode::FAILURE;
                }
            };
            let udid = match udid.as_deref().map(|name| host.address(name)).transpose() {
                Ok(device) => device.map(|d| d.id),
                Err(err) => {
                    eprintln!("{err}");
                    return ExitCode::FAILURE;
                }
            };
            run_flow_from(
                FrontEnd::SmixMaestro,
                FlowArgs {
                    flow,
                    udid,
                    bundle_id,
                    runner_port: target.port,
                    animations: false,
                    no_launch,
                    platform: match target.platform {
                        smix_target::Platform::Ios => FlowPlatform::Ios,
                        smix_target::Platform::Android => FlowPlatform::Android,
                    },
                    apps_config,
                    // The legacy smix-maestro binary uses defaults for
                    // these fields; `smix run` in smix-cli exposes them.
                    env_vars: Vec::new(),
                    debug_output: None,
                    verbose: false,
                    format: smix_adapter_maestro::OutputFormat::Human,
                    auto_activate: false,
                    metro_log_url: None,
                    metro_log_allowlist: Vec::new(),
                    app_log: false,
                    log_files: Vec::new(),
                    await_signal: None,
                    gate_signal: None,
                    gate_signal_timeout_ms: 60_000,
                    expect_log_clean: false,
                    fixture_registry: None,
                    force_key_events: false,
                    settle: None,
                    give_up_when_still: None,
                    no_fail_annotate: false,
                    // The legacy binary injects no config; each switch keeps
                    // its own `SMIX_*` env fallback.
                    auto_ocr_fallback: None,
                    ai_assertions: None,
                    assert_screenshot_no_autorecord: None,
                    launch_fresh_force_reinstall: None,
                },
            )
            .await
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn an_omitted_port_and_platform_reach_device_resolution() {
        let args = Cli::command()
            .try_get_matches_from(["smix-maestro", "test", "--udid", "phone", "flow.yaml"])
            .unwrap();
        let test = args.subcommand_matches("test").unwrap();
        assert!(
            test.value_source("runner_port") != Some(clap::parser::ValueSource::DefaultValue),
            "clap selected the runner port"
        );
        assert!(
            test.value_source("platform") != Some(clap::parser::ValueSource::DefaultValue),
            "clap selected the platform"
        );
    }
}

//! smix — AI-native iOS Simulator automation CLI (binary entry).
//!
//! `smix sim` is the sole device-control surface — raw `simctl` is not
//! expected in workflows. Every device argument accepts an explicit
//! UDID or an alias recorded in this machine's registry (resolved
//! deterministically by `smix_simctl::registry`; never against the live
//! simulator set). Unwrapped long-tail subcommands go through
//! `smix sim exec`, which keeps simctl's original argument shape and
//! injects the resolved UDID.

// Every `print!` / `println!` in this crate is these, not std's: they are
// defined before the modules below so textual scoping hands them to all of
// them. std's versions panic when the reader has gone (SP1) — see
// `write_stdout`.
macro_rules! print {
    ($($arg:tt)*) => { $crate::write_stdout(format_args!($($arg)*)) };
}
macro_rules! println {
    () => { $crate::write_stdout(format_args!("\n")) };
    ($($arg:tt)*) => { $crate::write_stdout(format_args!("{}\n", format_args!($($arg)*))) };
}

mod act;
mod boot_lock;
mod budget;
mod budget_cmd;
mod cleanup_cmd;
mod command_devices;
mod footprint;
mod host;
mod host_files;
mod host_remote;
mod host_view;
mod process_entry;
mod settings_cmd;
mod sim_device;
use sim_device::sim_action_device;
mod accessibility_cmd;
mod annotation_spec;
mod app_data_cmd;
mod authoring;
mod bench;
mod boot_avd;
mod boot_cold;
mod boot_record;
mod boot_said;
mod boot_unlock;
mod capsule;
mod capsule_down;
mod crown_cmd;
mod describe_cmd;
mod drag_cmd;
mod fill_secret;
mod hover_cmd;
mod keyboard_cmd;
mod locale_cmd;
mod lock_cmd;
mod log_sources;
mod navigation_cmd;
mod notification_cmd;
mod orientation_cmd;
mod outcome;
mod permission_cmd;
mod pinch_cmd;
mod platform;
mod push_cmd;
mod runner_target;
mod scope_lease;
mod scope_text;
mod settle_flags;
mod sim_crashes;
mod status_cmd;
mod stored_prefix;
mod swipe_cmd;
mod terminate_cmd;
mod tree_cmd;
mod tree_note;
mod window_cmd;
use platform::RunPlatform;
mod departures;
mod device_for;
mod device_hub;
mod device_in_use;
mod device_ownership;
mod env_orphans;
use device_ownership::BootClaim;
mod doctor_cmd;
mod down;
/// Distributed `smix run --nodes`: roster parsing, cross-node flow
/// sharding, readiness gate, ssh fan-out and merged reporting.
mod federation;
mod fence;
#[cfg(test)]
mod guide_gate;
mod lease_action;
mod lease_cmd;
mod lease_words;
mod ledger_walk;
mod legacy;
mod migrate_cmd;
mod parallel;
mod readiness;
mod record_cmd;
mod register_emulator;
mod registry_migrate;
mod registry_said;
mod reverse_cmd;
mod run_device;
mod runner_down;
mod running_devices;
mod sim_create;
mod sim_create_ios;
mod sim_delete;
mod sim_launch;
mod sim_list;
mod sim_log;
mod sim_read_back;
mod sim_repair;
mod sim_shutdown;
mod sim_split;
mod teardown_gate;
use device_for::device_control_for;

mod args;
mod cmd;
mod device_lease;
mod device_resolve;
mod error;
mod sim_guard;

pub(crate) use args::{
    AuthoringAction, CapsuleAction, Cli, Cmd, DiagnosticAction, FillArgs, FindArgs, PressKeyArgs,
    RecordAction, RunArgs, RunnerAction, ScrollArgs, SimAction, TapArgs, TreeArgs, WaitForArgs,
    parse_kv_pair, parse_on_off,
};
use cmd::diagnostic::cmd_diagnostic;
use cmd::yaml::cmd_annotate;
use device_lease::hold_run_lease;
pub(crate) use device_lease::with_device_lease;
pub(crate) use device_resolve::{
    adb_knows, android_devices, device_kind_of, load_registry, lookup_registered, may_ask_release,
    registry_path, resolve_android_serial, resolve_device,
};
use device_resolve::{
    alias_needs_identity_check, emulator_address_refusal, emulator_alias_address,
    emulator_console_path, free_console_serial, resolution_json, resolution_line,
};
pub(crate) use error::CliError;
use sim_guard::{guard_destructive_action, guard_sim_verb};
use smix_simctl::SimctlClient;
use std::process::ExitCode;

/// Set once stdout's reader has gone; every later write is dropped.
static STDOUT_READER_LEFT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// What `print!` and `println!` do in this crate.
///
/// A reader that stops reading (`smix sim list | head -1`) is not a
/// failure of the work: smix stops writing and finishes, and the exit code
/// reports the work. SIGPIPE's default would also kill smix when a child it
/// feeds on stdin exits early, and exiting at once would leave a device
/// halfway through a flow. No command relies on SIGPIPE to stop.
///
/// Any other write error is std's panic, unchanged.
fn write_stdout(args: std::fmt::Arguments<'_>) {
    // with `--json` stdout carries the command's object and nothing else
    if outcome::json() {
        return;
    }
    put_stdout(args);
}

/// Write to stdout whatever the output mode; see [`write_stdout`].
fn put_stdout(args: std::fmt::Arguments<'_>) {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    if STDOUT_READER_LEFT.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = std::io::stdout().lock().write_fmt(args) {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            STDOUT_READER_LEFT.store(true, Ordering::Relaxed);
            return;
        }
        panic!("failed printing to stdout: {e}");
    }
}

fn main() -> ExitCode {
    process_entry::run(run_main())
}

async fn run_main() -> ExitCode {
    let cli: Cli = fill_secret::parse_or_exit();
    // before `--host`: an owner that is not one is refused here rather than
    // after the other machine's lock was taken, and one given as a flag is
    // in the environment sent over, where the lock's note reads it
    if let Err(e) = status_cmd::adopt_owner(cli.owner.as_deref()) {
        eprintln!("error: {e}");
        return ExitCode::from(2);
    }
    if let Some(host) = cli.host.as_deref() {
        return host_remote::run(host, &cli, &std::env::args().collect::<Vec<_>>());
    }
    let (code, failure) = match run(cli).await {
        Ok(code) => (code, None),
        Err(CliError::DeviceInUse(e)) => {
            eprintln!("error: {e}");
            (ExitCode::from(device_in_use::EXIT_CODE), None)
        }
        Err(CliError::Failed { said, failure }) => (runner_target::fail(&said), Some(failure)),
        Err(e) => (runner_target::fail(&e.to_string()), None),
    };
    outcome::finish(code, failure.as_deref());
    code
}

/// The command as typed, verb and first argument: `smix sim boot`,
/// `smix run flows/login.yaml`. Enough to say who noticed something.
fn invoked_as() -> String {
    let args: Vec<String> = std::env::args().skip(1).take(2).collect();
    format!("smix {}", args.join(" "))
}

async fn run(cli: Cli) -> Result<ExitCode, CliError> {
    // Enable subprocess-ring persistence so
    // `/diagnostic/dump` payloads survive supervisor cycles that used
    // to wipe the in-memory ring. Best-effort — a machine with no home
    // for smix's data is a no-op.
    if let Some(diag_root) = smix_lease::store::machine_root() {
        // One store directory for all three. They used to be three JSON
        // files here; passing the old filenames still worked (the store
        // resolves a `.json` path to its parent) but it read as though
        // smix still wrote them.
        smix_store::telemetry::set_subprocess_ring_persist_path(diag_root.clone());
        // resetAppData counter persistence so
        // `smix diagnostic dump` (later, separate process) sees the
        // count from any prior `smix run` invocations.
        smix_store::telemetry::set_reset_app_data_counters_persist_path(diag_root.clone());
        // Flow-attempts persistence for retry
        // attribution. `smix run` records per-flow attempts here,
        // `smix diagnostic dump` reads back for the `recent flows`
        // section.
        smix_store::telemetry::set_flow_attempts_persist_path(diag_root);
    }

    // Before the verbs that touch devices, compare the ledgers with what
    // is here. A device that left while a ledger still described it is
    // kept as a fact by whichever of these runs next — the only moment
    // anything will ever notice.
    if departures::noticed_before(&cli.cmd) {
        departures::notice(&invoked_as()).await;
    }
    if let Some(code) = scope_lease::gate(&cli.cmd) {
        return Ok(code);
    }

    let simctl = SimctlClient::new();
    match cli.cmd {
        Cmd::Status { device, all, json } => {
            return status_cmd::run(status_cmd::Ask { device, all, json }).await;
        }
        Cmd::Cleanup { dry_run, orphans } => return cmd::machine::cleanup(dry_run, orphans).await,
        Cmd::Doctor {
            json,
            runner_port: port,
        } => doctor_cmd::cmd_doctor(&simctl, json, act::runner_port(port)?).await?,
        Cmd::Bench {
            update_baseline,
            current_file,
            baseline_file,
        } => return cmd::bench::bench(update_baseline, current_file, baseline_file).await,
        Cmd::Diagnostic { action } => cmd_diagnostic(action).await?,
        Cmd::Sim { action } => return cmd::sim(simctl, action).await,
        Cmd::Runner { action } => return cmd::runner(action).await,
        Cmd::Down { runner_port: port } => return cmd::machine::down(port).await,
        Cmd::Guard {
            action: fence::GuardAction::Lifecycle,
        } => return Ok(std::process::ExitCode::from(fence::guard_lifecycle()?)),
        Cmd::Lease { action } => return cmd::lease::lease(action).await,
        Cmd::Record { action } => {
            record_cmd::run(action).await?;
        }
        Cmd::Capsule { action } => return cmd::capsule::capsule(action).await,
        Cmd::Tap(args) => return cmd::act::tap(args).await,
        Cmd::Find(args) => return cmd::act::find(args).await,
        Cmd::WaitFor(args) => return cmd::act::wait_for(args).await,
        Cmd::Fill(args) => return cmd::act::fill(args).await,
        Cmd::PressKey(args) => return cmd::act::press_key(args).await,
        Cmd::Scroll(args) => return cmd::act::scroll(args).await,
        Cmd::Pinch(args) => return cmd::act::pinch(args).await,
        Cmd::RotateCrown(args) => return cmd::act::rotate_crown(args).await,
        Cmd::LongPress(args) => return cmd::act::long_press(args).await,
        Cmd::Drag(args) => return cmd::act::drag(args).await,
        Cmd::Hover(args) => return cmd::act::hover(args).await,
        Cmd::WindowSize(args) => return cmd::act::window_size(args).await,
        Cmd::Swipe(args) => return cmd::act::swipe(args).await,
        Cmd::HideKeyboard(t) => return cmd::act::hide_keyboard(t).await,
        Cmd::Tree(args) => return cmd::screen::tree(args).await,
        Cmd::Describe(args) => return cmd::screen::describe(args).await,
        Cmd::SystemPopups { json, target } => {
            return cmd::screen::system_popups(json, target).await;
        }
        Cmd::SystemPopupAction {
            popup_id,
            button_id,
            target,
        } => return cmd::screen::system_popup_action(popup_id, button_id, target).await,
        Cmd::Run(args) => return cmd::run::run(args).await,
        Cmd::Migrate { paths, in_place } => {
            return migrate_cmd::cmd_migrate(paths, in_place).await;
        }
        Cmd::Annotate {
            input,
            output,
            annotations,
            compression,
            font,
        } => {
            return cmd_annotate(input, output, annotations, compression, font).await;
        }
        Cmd::Authoring { action } => return cmd::authoring::authoring(action).await,
    }
    Ok(ExitCode::SUCCESS)
}

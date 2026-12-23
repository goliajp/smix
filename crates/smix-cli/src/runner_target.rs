//! Which runner a command drives: the arguments every runner verb shares.

use crate::platform::RunPlatform;

#[derive(clap::Args, Debug)]
pub struct RunnerTarget {
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub platform: Option<RunPlatform>,
}

/// Whether a named device is an Android one, from its known kind. It
/// picks which book says what a port reaches (adb's forwards, or the
/// process on the port).
fn is_android(device: &str) -> Result<bool, crate::CliError> {
    known_device_kind(device)
        .and_then(|kind| android_from(device, kind))
        .map_err(crate::cmd::runner::whose::no_platform)
}

/// A device nothing classifies is not guessed from its name: a serial
/// shaped `emulator-<port>` may be one adb no longer lists.
fn android_from(
    device: &str,
    kind: Option<smix_simctl::registry::DeviceKind>,
) -> Result<bool, smix_target::NoPlatform> {
    match kind {
        Some(kind) => Ok(smix_target::Platform::of(kind) == smix_target::Platform::Android),
        None => Err(smix_target::NoPlatform::Device(device.to_string())),
    }
}

pub(crate) fn runner_dial_port(
    flag: Option<u16>,
    device: Option<&str>,
) -> Result<u16, crate::CliError> {
    let ask = ask(flag, device, None)?;
    name_the_device(device, device.map(is_android).transpose()?.unwrap_or(false))?;
    let (port, _) = crate::host::host()
        .port(&ask)
        .map_err(crate::cmd::runner::whose::not_dialled)?;
    Ok(port)
}

/// Resolve the port a command without a device name will contact.
pub(crate) fn unnamed_port(
    flag: Option<u16>,
    platform: Option<RunPlatform>,
) -> Result<u16, crate::CliError> {
    crate::host::host()
        .port(&ask(flag, None, platform)?)
        .map(|(port, _)| port)
        .map_err(crate::cmd::runner::whose::not_dialled)
}

fn ask(
    flag: Option<u16>,
    device: Option<&str>,
    platform: Option<RunPlatform>,
) -> Result<smix_target::Ask<'_>, crate::CliError> {
    smix_target::Ask {
        device,
        port: flag,
        env_port: None,
        platform: platform.map(|p| match p {
            RunPlatform::Ios => smix_target::Platform::Ios,
            RunPlatform::Android => smix_target::Platform::Android,
        }),
    }
    .with_process_env()
    .map_err(|e| crate::CliError::said(smix_error::Cause::Flow, e.to_string()))
}

/// Dial both the port and the platform a CLI verb should drive, so
/// `fill` / `find` reach the driver the flow path already uses. The port
/// keeps `runner_dial_port`'s flag → env → recorded runner → registry →
/// platform default ladder;
/// the platform is read from the device the same way `smix run` reads it
/// (C1) — one rule at both entrances. No `--device` lets the dialed
/// port's registered holder decide (the consumer's `--runner-port 22088`
/// usage). An unclassifiable target is an error, not a silent iOS drive
/// that would 501 on Android.
pub(crate) fn runner_dial_target(
    flag: Option<u16>,
    device: Option<&str>,
    platform: Option<RunPlatform>,
) -> Result<(u16, smix_driver::Platform), crate::CliError> {
    let target = crate::host::host()
        .target(&ask(flag, device, platform)?)
        .map_err(crate::cmd::runner::whose::not_dialled)?;
    let android = target.platform == smix_target::Platform::Android;
    name_the_device(device, android)?;
    let plat = if android {
        smix_driver::Platform::Android
    } else {
        smix_driver::Platform::Ios
    };
    Ok((target.port, plat))
}

/// The key a project's device pointer is stored under: the workspace
/// root (the nearest ancestor with a `.smix/`), canonicalized, or the
/// cwd when there is no workspace. Lenient on purpose — a `run` outside
/// a workspace still resolves to a key, just one with no pointer, so it
/// falls through to the old behaviour rather than failing.
pub(crate) fn project_key() -> String {
    let cwd = std::env::current_dir().unwrap_or_default();
    let root = smix_capsule::runner::workspace_root(&cwd).unwrap_or_else(|| cwd.clone());
    std::fs::canonicalize(&root)
        .unwrap_or(root)
        .to_string_lossy()
        .into_owned()
}

/// What kind of device a name on the command line is, when anything
/// says: the registry, else the device itself — an emulator serial adb
/// lists, or a UDID simctl lists. `None` when nothing does, which is the
/// only case `--platform` has to settle; an adb that did not say in time is
/// an error.
pub(crate) fn known_device_kind(
    device: &str,
) -> Result<Option<smix_simctl::registry::DeviceKind>, smix_target::NoPlatform> {
    crate::host::host().kind_of(device)
}

/// The port the runner smix brought up on `device` answers on, while the
/// process the ledger recorded for it is still the one running.
///
/// It comes ahead of the registry's `runnerPort`: that is where a runner
/// for the device is meant to be bound, this is where one is. Without it
/// a runner brought up on its platform's default was dialled on the
/// registered port, or on the other platform's default.
pub(crate) fn recorded_runner_port(device: &str) -> Result<Option<u16>, crate::CliError> {
    crate::host::host()
        .recorded_runner_port(device)
        .map_err(crate::cmd::runner::whose::not_dialled)
}

/// Refuse what a runner on this simulator would spoil or be ended by.
pub(crate) fn refuse_beside_a_runner(udid: &str, what: &str) -> Result<(), crate::CliError> {
    match crate::runner_target::recorded_runner_port(udid)? {
        None => Ok(()),
        // a runner of this machine's holds the simulator
        Some(port) => Err(crate::CliError::host(format!(
            "{udid} has a runner up on port {port}, and {what}. Stop it first:\n  \
             smix runner down --device {udid}\n\
             `smix sim screenshot` works without one."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn port_helps(cmd: &clap::Command, path: &str, out: &mut Vec<(String, String)>) {
        for arg in cmd.get_arguments() {
            if arg.get_long() == Some("runner-port") {
                let help = arg
                    .get_long_help()
                    .or(arg.get_help())
                    .map(|h| h.to_string());
                out.push((path.to_string(), help.unwrap_or_default()));
            }
        }
        for sub in cmd.get_subcommands() {
            port_helps(sub, &format!("{path} {}", sub.get_name()), out);
        }
    }

    // every verb that dials a runner by device says where an unset port
    // comes from; 24.0.0 changed the order and left the old sentence on
    // every port flag that still read "SMIX_RUNNER_PORT env or 22087"
    #[test]
    fn a_port_left_unset_is_described_by_the_dial_order() {
        let mut helps = Vec::new();
        port_helps(&crate::Cli::command(), "smix", &mut helps);
        let dialled: Vec<_> = helps
            .iter()
            .filter(|(_, h)| h.contains("unset: SMIX_RUNNER_PORT"))
            .collect();
        assert!(
            dialled.len() >= 19,
            "only {} `--runner-port` helps name SMIX_RUNNER_PORT — the walk lost the verbs",
            dialled.len()
        );
        let stale: Vec<_> = dialled
            .iter()
            .filter(|(_, h)| !(h.contains("--device") && h.contains("28080")))
            .map(|(p, _)| p.as_str())
            .collect();
        assert!(
            stale.is_empty(),
            "`--runner-port` help still says the old order: {stale:?}"
        );
    }

    /// A device this machine has not registered is driven as the caller
    /// says, the way `smix run --platform` drives it — a consumer's fresh
    /// machine knew none of its emulators, and `wait-for` had no way to say.
    #[test]
    fn a_platform_said_outright_drives_an_unregistered_device() {
        let (port, plat) = runner_dial_target(
            Some(28999),
            Some("emulator-5998"),
            Some(RunPlatform::Android),
        )
        .unwrap();
        assert_eq!(port, 28999);
        assert_eq!(plat, smix_driver::Platform::Android);
    }
}

/// The `smix runner up` that would bring back a runner for `device`, with
/// the app it was last brought up for when its ledger still says, and a
/// placeholder to fill in when it does not.
pub(crate) fn runner_up_command(device: &str, android: bool) -> String {
    let id = crate::lookup_registered(device).map_or_else(|| device.to_string(), |s| s.udid);
    let bundle = smix_capsule::runner::machine_leases()
        .and_then(|leases| recorded_bundle(&leases, &id))
        .ok()
        .flatten();
    command_to_bring_up(device, android, bundle.as_deref())
}

/// The app the runner recorded for `id` was brought up for.
pub(crate) fn recorded_bundle(
    leases: &smix_lease::store::LeaseDir,
    id: &str,
) -> Result<Option<String>, String> {
    use smix_lease::Resource;
    let lease = smix_lease::store::read(leases, id).map_err(|e| e.to_string())?;
    Ok(lease.and_then(|lease| {
        lease.known_resources().find_map(|r| match r {
            Resource::Runner { bundle, .. } | Resource::AndroidRunner { bundle, .. } => {
                bundle.clone()
            }
            _ => None,
        })
    }))
}

fn command_to_bring_up(device: &str, android: bool, bundle: Option<&str>) -> String {
    let platform = if android { " --platform android" } else { "" };
    let bundle = bundle.unwrap_or("<your-app>");
    format!("smix runner up --device {device}{platform} --app {bundle}")
}

#[cfg(test)]
mod bring_up_tests {
    use super::command_to_bring_up;

    #[test]
    fn an_emulator_serial_nothing_knows_is_not_guessed_android() {
        let got = super::android_from("emulator-9999", None);
        assert!(
            matches!(&got, Err(smix_target::NoPlatform::Device(d)) if d == "emulator-9999"),
            "expected NoPlatform::Device, got {got:?}"
        );
        assert_eq!(
            super::android_from("x", Some(smix_simctl::registry::DeviceKind::Emulator)),
            Ok(true)
        );
    }

    #[test]
    fn the_command_names_the_device_the_platform_and_the_app() {
        assert_eq!(
            command_to_bring_up("emulator-6560", true, Some("com.example.app")),
            "smix runner up --device emulator-6560 --platform android --app com.example.app"
        );
        assert_eq!(
            command_to_bring_up("sim-a", false, None),
            "smix runner up --device sim-a --app <your-app>"
        );
    }
}

/// The device the command line named, with the book that says which
/// device a port reaches. Set once, when the verb dials its port.
static NAMED_DEVICE: std::sync::OnceLock<Named> = std::sync::OnceLock::new();

struct Named {
    id: String,
    probe: smix_target::port_owner::OwnerProbe,
    /// The device, when it was a phone as the command began: a row taken
    /// away later does not make it another kind of device.
    phone: Option<smix_target::Phone>,
}

/// Record the device the command named, so every runner client this
/// process builds refuses a port that reaches another one. `smix run`
/// refused that before its first request; the one-shot verbs built
/// their clients bare and read whichever device held the port.
fn name_the_device(device: Option<&str>, android: bool) -> Result<(), crate::CliError> {
    if let Some(d) = device {
        let probe = if android {
            smix_target::port_owner::OwnerProbe::Android
        } else {
            smix_target::port_owner::OwnerProbe::Ios
        };
        // the port's owner is known by UDID or serial, never by alias
        let host = crate::host::host();
        let id = match host.registered(d) {
            Some(sim)
                if sim.kind == smix_simctl::registry::DeviceKind::Emulator && sim.udid != d =>
            {
                host.address(d)
                    .map_err(crate::cmd::runner::whose::not_dialled)?
                    .id
            }
            Some(sim) => sim.udid.clone(),
            None => d.to_string(),
        };
        let phone = match host.registered(d) {
            Some(sim) => sim.kind.is_physical().then(|| smix_target::Phone::of(&id)),
            None => smix_target::Phone::known(&id),
        }
        .map(smix_target::Phone::guarded);
        let _ = NAMED_DEVICE.set(Named { id, probe, phone });
    }
    Ok(())
}

mod acted_on;
pub(crate) mod unanswered;
pub(crate) use acted_on::acted_on;

/// Print a command's failure and give its exit code, 1.
pub(crate) fn fail(error: &str) -> std::process::ExitCode {
    eprintln!("error: {error}");
    std::process::ExitCode::from(1)
}

/// The command that starts a runner on the device the command line named.
fn start_for_the_named_device() -> Option<String> {
    let Named { id, probe, .. } = NAMED_DEVICE.get()?;
    let android = matches!(probe, smix_target::port_owner::OwnerProbe::Android);
    Some(runner_up_command(id, android))
}

/// A runner client on `port` that checks, before its first request, that
/// the port reaches the device the command named.
pub(crate) fn runner_client(port: u16) -> smix_runner_client::HttpRunnerClient {
    acted_on::dialled(port);
    let client = smix_runner_client::HttpRunnerClient::new(port);
    match NAMED_DEVICE.get() {
        Some(Named { id, probe, phone }) => {
            let client = client.with_port_owner_check(Some(id.clone()), probe.checker());
            match phone {
                Some(phone) => client.with_reach_check(phone.check()),
                None => client,
            }
        }
        None => client,
    }
}

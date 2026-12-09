//! The sim-registry family: which devices this workspace knows by name.

use crate::CliError;
use crate::SimAction;
use crate::host;
use crate::load_registry;
use crate::outcome::Device;
use crate::register_emulator;
use crate::registry_path;
use crate::registry_said;
use crate::resolution_json;
use crate::resolution_line;
use crate::resolve_device;
use crate::runner_target::project_key;
use crate::sim_list;
use crate::stored_prefix;
use smix_simctl::SimctlClient;
use smix_simctl::registry;
use smix_simctl::registry::SimRegistry;
use std::process::ExitCode;

/// Make this tree a workspace when it is not inside one: `.smix/` is what
/// `runner up` walks up to find, and where a run's traces and runner
/// state go. Device records live on the machine, so nothing else creates
/// it. Below an existing workspace a second one would capture every
/// later command run there.
fn make_workspace_if_none() -> Result<(), CliError> {
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Other(format!("cannot determine cwd: {e}")))?;
    if smix_capsule::runner::workspace_root(&cwd).is_some() {
        return Ok(());
    }
    let workspace = cwd.join(".smix");
    std::fs::create_dir(&workspace)
        .map_err(|e| CliError::Other(format!("create {}: {e}", workspace.display())))
}

/// What follows a registration that stood: the workspace, and the
/// project's default device. Nothing here runs for one that was refused.
fn after_registering(alias: &str, kind: smix_simctl::registry::DeviceKind) -> Result<(), CliError> {
    make_workspace_if_none()?;
    if kind.is_physical() {
        // a default is a device driven without being named
        println!(
            "{alias} is a physical device, so it is never a project's default: \
             name it each time with --device {alias}"
        );
        return Ok(());
    }
    default_here_if_none(alias)
}

/// The first simulator or emulator registered from a project is the one
/// `smix run` there uses when no `--device` is given. A later
/// registration leaves it alone.
fn default_here_if_none(alias: &str) -> Result<(), CliError> {
    let path = registry_path()?;
    let project = project_key();
    let has_one = SimRegistry::project_alias(&path, &project)
        .map_err(|e| CliError::Other(format!("read project device: {e}")))?
        .is_some();
    if !has_one {
        SimRegistry::set_project_alias(&path, &project, alias)
            .map_err(|e| CliError::Other(format!("record project device: {e}")))?;
        println!("{alias} is this project's default device");
    }
    Ok(())
}

/// `smix sim register`: write a device down under an alias.
async fn register(
    simctl: SimctlClient,
    args: crate::args::RegisterArgs,
) -> Result<ExitCode, CliError> {
    let crate::args::RegisterArgs {
        alias,
        device: udid,
        locale,
        runner_port,
        runner_bundle_prefix,
        kind,
        name,
        avd,
    } = args;
    let kind = kind.to_registry();
    // refused before anything is written: only a physical
    // iPhone's runner is signed
    if runner_bundle_prefix.is_some()
        && let Some(why) = registry::runner_bundle_prefix_refusal(kind)
    {
        return Err(CliError::Other(format!(
            "{why} Register {alias} without --runner-bundle-prefix, or with \
             --kind physical-ios if it is an iPhone."
        )));
    }
    if runner_bundle_prefix.is_some() {
        stored_prefix::can_be_kept().map_err(CliError::Other)?;
    }
    let udid = registry::canonical_identifier(kind, &udid);
    registry::identifier_fits(kind, &udid).map_err(|e| CliError::Other(e.to_string()))?;
    if kind == smix_simctl::registry::DeviceKind::Emulator {
        register_emulator::register(
            &alias,
            &udid,
            avd.as_deref(),
            name,
            locale,
            runner_port,
            kind,
        )
        .await?;
        stored_prefix::set(&udid, None).map_err(CliError::Other)?;
        after_registering(&alias, kind)?;
        registry_said::registered(&alias, &udid);
        return Ok(std::process::ExitCode::SUCCESS);
    }
    if avd.is_some() {
        return Err(CliError::Other(
            "--avd names an Android emulator's AVD; pass --kind emulator".into(),
        ));
    }
    // A physical device is taken as given.
    //
    // simctl lists simulators and nothing else, so the
    // lookup below would refuse every phone that exists. The
    // identifier is whatever addresses it — a UDID for iOS,
    // an adb serial for Android — and neither is checked
    // against a catalogue, because there is no catalogue to
    // check against. Registration is the deliberate act;
    // that is the whole point of requiring it.
    if kind.is_physical() {
        let path = registry_path()?;
        let outcome = SimRegistry::register(
            &path,
            &alias,
            smix_simctl::registry::RegisteredSim {
                device_name: name.unwrap_or_else(|| alias.clone()),
                udid: udid.clone(),
                runtime: String::new(),
                device_type: String::new(),
                avd_name: None,
                locale,
                runner_port,
                kind,
                // Never on by registration. Allowing
                // destruction has to be its own decision, or
                // it is not a decision.
                destructive_opt_in: false,
            },
        )?;
        host::forget();
        // a registration says the whole of the device's settings: none given, none kept
        stored_prefix::set(&udid, runner_bundle_prefix.as_deref()).map_err(CliError::Other)?;
        let verb = match outcome {
            smix_simctl::registry::RegisterOutcome::Added => "registered",
            smix_simctl::registry::RegisterOutcome::Updated => "updated",
        };
        println!(
            "{verb}: {alias} → {udid} (physical device) in {}",
            smix_simctl::registry::store_dir(&path).display()
        );
        println!(
            "destructive actions are refused on it until \
         `smix sim allow-destructive --device {alias}`"
        );
        after_registering(&alias, kind)?;
        registry_said::registered(&alias, &udid);
        return Ok(std::process::ExitCode::SUCCESS);
    }
    // The shape check that used to live here now runs above
    // for every kind, and names the right world when it
    // refuses — telling an Android user their serial "is not
    // UDID-form" described the shape of a thing they were not
    // registering.
    let devices = simctl.list_devices().await?;
    let device = devices
        .iter()
        .find(|d| d.udid.eq_ignore_ascii_case(&udid))
        .ok_or_else(|| {
            CliError::Other(format!(
                "simctl knows no device {udid} — check `smix sim list`"
            ))
        })?;
    // The machine registry, which `open_store` creates on
    // first write — register is the one verb that has to
    // work before any registry exists. It used to fall
    // back to `.smix/sims.json` in the working directory
    // when that resolution failed, which meant a device
    // record landing somewhere no other tree would ever
    // read. There is no good place to put it silently.
    let path = registry_path()?;
    let outcome = SimRegistry::register(
        &path,
        &alias,
        smix_simctl::registry::RegisteredSim {
            device_name: device.name.clone(),
            udid: device.udid.to_ascii_uppercase(),
            runtime: device.runtime_identifier.clone(),
            device_type: device.device_type_identifier.clone(),
            avd_name: None,
            locale,
            runner_port,
            // Not a guess: this record is built from what
            // `simctl list devices` returned, and simctl only
            // ever lists simulators. A physical device is
            // registered by a different path.
            kind: smix_simctl::registry::DeviceKind::Simulator,
            destructive_opt_in: false,
        },
    )?;
    host::forget();
    stored_prefix::set(&device.udid.to_ascii_uppercase(), None).map_err(CliError::Other)?;
    let verb = match outcome {
        smix_simctl::registry::RegisterOutcome::Added => "registered",
        smix_simctl::registry::RegisterOutcome::Updated => "updated",
    };
    // The store, not `sims.json` — the file this used to
    // name is no longer written, and pointing a user at it
    // sends them to look at stale bytes or nothing at all.
    println!(
        "{verb}: {alias} → {} ({}) in {}",
        device.udid,
        device.name,
        smix_simctl::registry::store_dir(&path).display()
    );
    after_registering(&alias, smix_simctl::registry::DeviceKind::Simulator)?;
    registry_said::registered(&alias, &device.udid);
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::List { json, registered } => sim_list::run(json, registered).await?,
        SimAction::Unregister { alias } => {
            let path = registry_path()?;
            let sim = SimRegistry::unregister(&path, &alias)
                .map_err(|e| CliError::Other(e.to_string()))?;
            host::forget();
            println!("forgot `{alias}` -> {} in {}", sim.udid, path.display());
            // what is kept by the device's id goes with its last alias
            let named = |(_, row): (&str, &registry::RegisteredSim)| {
                row.udid.eq_ignore_ascii_case(&sim.udid)
            };
            if !load_registry().registry.all().any(named) {
                stored_prefix::forget_device(&sim.udid).map_err(|e| {
                    CliError::Other(format!(
                        "{alias} is gone from the registry, and not everything this machine \
                         kept for {}: {e}",
                        sim.udid
                    ))
                })?;
            }
            let was = Device {
                id: sim.udid,
                kind: sim.kind,
            };
            registry_said::unregistered(&alias, was);
        }
        SimAction::Resolve { device, json } => {
            let id = resolve_device(&device)?;
            let view = load_registry();
            let resolved = view.resolve_ref(&device).ok();
            let sim = view.registry.lookup(&device);
            let source = resolved
                .as_ref()
                .map_or(smix_simctl::registry::Source::Literal, |r| r.source.clone());
            if json {
                crate::outcome::print_read_compact(
                    true,
                    &resolution_json(&device, &id, resolved.as_ref(), sim, &source),
                );
            } else {
                eprintln!("{}", resolution_line(&device, sim, &source));
                println!("{id}");
            }
        }
        SimAction::Register(args) => return register(simctl, args).await,
        SimAction::AllowDestructive { device } => {
            let path = registry_path()?;
            let allowed = smix_simctl::registry::SimRegistry::allow_destructive(&path, &device);
            host::forget();
            match allowed {
                Ok((alias, already)) => {
                    registry_said::allowed(&alias);
                    if already {
                        println!("{alias}: destructive actions were already allowed");
                    } else {
                        println!(
                            "{alias}: destructive actions allowed — \
                         erase / uninstall / keychain-reset will now run on it"
                        );
                    }
                }
                Err(e) => return Err(CliError::Other(e.to_string())),
            }
        }
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

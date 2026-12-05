//! The sim-registry family: which devices this workspace knows by name.

use crate::CliError;
use crate::SimAction;
use crate::budget;
use crate::host;
use crate::init;
use crate::load_registry;
use crate::register_emulator;
use crate::registry_path;
use crate::resolution_json;
use crate::resolution_line;
use crate::resolve_device;
use crate::runner_target::project_key;
use crate::sim_list;
use smix_simctl::SimctlClient;
use smix_simctl::registry;
use smix_simctl::registry::SimRegistry;
use std::path::Path;
use std::process::ExitCode;

pub(crate) async fn cmd_init(
    simctl: &SimctlClient,
    alias: Option<&str>,
    device: Option<&str>,
    app: Option<&Path>,
) -> Result<(), CliError> {
    // Make this tree a workspace first, before anything here can refuse.
    //
    // `.smix/` is what `runner up` walks up to find, and where a run's
    // traces, cells and runner state go — checkout-scoped facts, which
    // the move of device records to the machine did not touch. It used
    // to appear as a side effect of writing the registry into it; once
    // the registry went elsewhere, nothing created it, and on a machine
    // that had never run smix `init` reported success while the next
    // command answered "no .smix/ workspace found upward". CI found it
    // on a clean runner; here every tree already had one from before.
    //
    // Before the device is resolved rather than after, because which
    // simulator you name is a separate question from whether this tree
    // is a place smix can work in. An `init` that cannot find your
    // device should still leave you somewhere to run the next one.
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Other(format!("cannot determine cwd: {e}")))?;
    let workspace = cwd.join(".smix");
    std::fs::create_dir_all(&workspace)
        .map_err(|e| CliError::Other(format!("create {}: {e}", workspace.display())))?;
    // Omitted --alias derives from the project directory's name.
    let alias = alias
        .map(str::to_string)
        .unwrap_or_else(|| init::default_project_alias(&cwd));

    let devices = simctl.list_devices().await?;
    let candidates: Vec<init::Candidate> = devices
        .iter()
        .filter(|d| d.is_available)
        .map(|d| init::Candidate {
            udid: d.udid.clone(),
            name: d.name.clone(),
        })
        .collect();

    // The same resolution `smix sim register` uses. Init writing
    // anywhere else would produce a registry the rest of smix does not
    // read, which is worse than not writing one.
    let path = registry_path()?;
    // Every alias this machine already answers to, not just the ones in
    // the book being written: an alias that collides with another
    // checkout's is a name that means two devices depending on where you
    // stand, which is the thing this scope move exists to end.
    let existing: Vec<String> = load_registry().registry.sims().keys().cloned().collect();

    let plan = match init::plan_init(&candidates, &alias, device, &existing) {
        Ok(plan) => plan,
        Err(refusal) => {
            return Err(CliError::Other(format!(
                "{}\n{}",
                refusal.reason, refusal.remedy
            )));
        }
    };

    let sim = devices
        .iter()
        .find(|d| d.udid == plan.udid)
        .map(|d| registry::RegisteredSim {
            udid: d.udid.to_ascii_uppercase(),
            device_name: d.name.clone(),
            runtime: d.runtime_identifier.clone(),
            device_type: d.device_type_identifier.clone(),
            avd_name: None,
            runner_port: None,
            locale: None,
            // Same reason as `sim register`: this came from simctl, which
            // lists simulators and nothing else.
            kind: registry::DeviceKind::Simulator,
            destructive_opt_in: false,
        })
        .ok_or_else(|| CliError::Other(format!("device {} vanished mid-init", plan.udid)))?;
    SimRegistry::register(&path, &plan.alias, sim)
        .map_err(|e| CliError::Other(format!("register: {e}")))?;
    host::forget();

    // Record which device this project defaults to — a pointer (the alias
    // string, keyed by the project path) in the machine store, so a later
    // `smix run` here needs no --device. The alias's facts (UDID, kind)
    // stay in the registry; only the pointer is per-project.
    SimRegistry::set_project_alias(&path, &project_key(), &plan.alias)
        .map_err(|e| CliError::Other(format!("record project device: {e}")))?;

    println!(
        "registered `{}` -> {} in {} (this project's default device)",
        plan.alias,
        plan.udid,
        path.display()
    );

    // Registering a device is half of what someone arrives with; the other
    // half is an app. Installing it here is what lets the next command
    // carry a real bundle id instead of a placeholder to fill in.
    let bundle = match app {
        Some(app_path) => {
            // simctl refuses to install on a shut-down device, and a device
            // that was just registered is shut down. Booting is part of
            // installing here, not a step to leave someone to discover from
            // a raw CoreSimulator error code.
            // The boot is recorded like any other; it was not, and `smix
            // down` left running a simulator smix had turned on.
            budget::check_boot(&plan.udid, 0)
                .await
                .map_err(CliError::Other)?;
            let claim = smix_capsule::simulator_boot::claim_before_boot(simctl, &plan.udid)
                .await
                .map_err(CliError::Other)?;
            if let Err(e) = simctl.boot(&plan.udid).await
                && !e.to_string().contains("current state: Booted")
            {
                return Err(CliError::Other(format!("boot {}: {e}", plan.udid)));
            }
            smix_capsule::simulator_boot::record_simulator_boot(&plan.udid, claim);
            let id = bundle_id_of(app_path)?;
            simctl
                .install(&plan.udid, &app_path.display().to_string())
                .await
                .map_err(|e| CliError::Other(format!("install {}: {e}", app_path.display())))?;
            println!("installed {} ({id})", app_path.display());
            Some(id)
        }
        None => None,
    };

    println!();
    match bundle {
        Some(id) => println!("next: smix capsule up {} --bundle {id}", plan.alias),
        None => println!(
            "next: smix capsule up {} --bundle <your.bundle.id>",
            plan.alias
        ),
    }
    println!("      boots the device and starts the runner that carries every tap and query");
    Ok(())
}

/// The bundle id declared by an `.app`.
///
/// Read rather than asked for: it is already inside the bundle, and making
/// someone supply it is asking them to retype something they have no
/// reason to know by heart.
pub(crate) fn bundle_id_of(app: &Path) -> Result<String, CliError> {
    let plist = app.join("Info.plist");
    if !plist.exists() {
        return Err(CliError::Other(format!(
            "{} has no Info.plist — is it an .app bundle?",
            app.display()
        )));
    }
    let out = std::process::Command::new("plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(&plist)
        .output()
        .map_err(|e| CliError::Other(format!("plutil: {e}")))?;
    if !out.status.success() {
        return Err(CliError::Other(format!(
            "{} declares no CFBundleIdentifier",
            plist.display()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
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
                println!(
                    "{}",
                    resolution_json(&device, &id, resolved.as_ref(), sim, &source)
                );
            } else {
                eprintln!("{}", resolution_line(&device, sim, &source));
                println!("{id}");
            }
        }
        SimAction::Register {
            alias,
            udid,
            locale,
            runner_port,
            kind,
            name,
            avd,
        } => {
            let kind = kind.to_registry();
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
                 `smix sim allow-destructive {alias}`"
                );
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
        }
        SimAction::AllowDestructive { device } => {
            let path = registry_path()?;
            let allowed = smix_simctl::registry::SimRegistry::allow_destructive(&path, &device);
            host::forget();
            match allowed {
                Ok((alias, already)) => {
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

//! The runner family: bring the on-device runner up and down, forward it, install it.

use crate::CliError;
use crate::RunnerAction;
use crate::act;
use crate::boot_record;
use crate::budget;
use crate::device_ownership::BootClaim;
use crate::lookup_registered;
use crate::platform::RunPlatform;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::runner_down;
use crate::settings_cmd;
use smix_simctl::SimctlClient;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

/// `smix runner install --path <dir>`: that directory, replaced whole,
/// the previous tree kept beside it.
pub(crate) fn runner_install_into(target: &Path, force: bool) -> Result<(), CliError> {
    // An explicit path is one directory the caller owns:
    // replaced whole, the previous tree kept beside it.
    if !force
        && smix_runner_sources::stamp_is_current(
            smix_runner_sources::read_installed_version(target)
                .map_err(|e| CliError::Other(format!("runner install: {e}")))?
                .as_deref(),
        )
    {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).",
            target.display(),
            smix_runner_sources::SOURCES_VERSION
        );
        return Ok(());
    }
    let report = smix_runner_sources::extract_to(target, true)
        .map_err(|e| CliError::Other(format!("runner install: {e}")))?;
    let backup_note = report
        .backup
        .as_ref()
        .map(|b| format!(" (previous tree backed up to {})", b.display()))
        .unwrap_or_default();
    // Said out loud rather than done quietly:
    // deleting a directory the user never asked
    // about should not be something they discover
    // from `du`.
    let pruned_note = if report.pruned_backups.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} older backup tree(s), keeping the newest {}.",
            report.pruned_backups.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    println!(
        "runner install: extracted {} files at v{} into {}{}.{}",
        report.file_count,
        report.version_written,
        target.display(),
        backup_note,
        pruned_note
    );
    Ok(())
}

/// `smix runner install` with no path: the tree for this binary's sources
/// under the machine directory, which `runner up` would have extracted
/// anyway. `--force` removes that tree first — only this binary's; other
/// sources' trees, and a build running in one of them, are not touched.
pub(crate) fn runner_install_default(force: bool) -> Result<(), CliError> {
    let machine = smix_lease::store::machine_root().ok_or_else(|| {
        CliError::Other(
            "runner install: no HOME or XDG_DATA_HOME, so there is no machine directory".into(),
        )
    })?;
    let dir = smix_runner_sources::tree_dir(&machine, smix_runner_sources::RunnerPlatform::Ios);
    if force && dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| {
            CliError::Other(format!(
                "runner install --force: removing {}: {e}",
                dir.display()
            ))
        })?;
    }
    let ensured =
        smix_runner_sources::ensure_tree(&machine, smix_runner_sources::RunnerPlatform::Ios)
            .map_err(|e| CliError::Other(format!("runner install: {e}")))?;
    let pruned_note = if ensured.pruned.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} tree(s) of older sources, keeping the {} most recently used.",
            ensured.pruned.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    if ensured.extracted {
        println!(
            "runner install: extracted v{} into {}.{pruned_note}",
            smix_runner_sources::SOURCES_VERSION,
            ensured.dir.display()
        );
    } else {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).{pruned_note}",
            ensured.dir.display(),
            smix_runner_sources::SOURCES_VERSION
        );
    }
    Ok(())
}

/// Refuse `runner up` flags that only the iOS path implements.
///
/// The Android branch reads `--runner-port` and nothing else. It used to
/// accept the other three silently: `--bundle` went nowhere (the Android
/// runner is `am instrument`-hosted and learns its target from the
/// `App-Bundle-Id` header on each request, not at startup), so its help
/// text — "Required: `runner up` refuses to start without one" — was
/// false on this platform; `--runner-project` points at an .xcodeproj;
/// and `--supervise` promises a sidecar that `runner supervise` has no
/// Android path for at all, which is the worst of the three, because a
/// user who asked for supervision and got none is told nothing.
///
/// Same species as the four defects fixed the same week — a parameter
/// accepted and dropped — but one branch deep, where a scan for "clap
/// fields nobody reads" cannot see it: every one of these IS read, on
/// the other platform.
pub(crate) fn reject_ios_only_up_flags(
    runner_project: bool,
    supervise: bool,
) -> Result<(), String> {
    let offenders: Vec<&str> = [
        (runner_project, "--runner-project"),
        (supervise, "--supervise"),
    ]
    .into_iter()
    .filter_map(|(given, name)| given.then_some(name))
    .collect();

    if offenders.is_empty() {
        return Ok(());
    }

    Err(format!(
        "runner up --platform android does not implement {}: {} iOS-only. \
         Drop the flag — the Android runner builds no Xcode project and has no \
         supervise sidecar. What applies on this platform: --runner-port, \
         --bundle (the app to leave in front), --no-launch, --force, --take-over.",
        offenders.join(" / "),
        if offenders.len() == 1 {
            "it is"
        } else {
            "they are"
        },
    ))
}

pub(crate) async fn runner(root: PathBuf, action: RunnerAction) -> Result<ExitCode, CliError> {
    match action {
        RunnerAction::Up {
            device,
            device_flag,
            platform,
            bundle,
            runner_project,
            runner_port: port_flag,
            supervise,
            team,
            no_launch,
            force,
            take_over,
        } => {
            return up(
                root,
                device,
                device_flag,
                platform,
                bundle,
                runner_project,
                port_flag,
                supervise,
                team,
                no_launch,
                force,
                take_over,
            )
            .await;
        }
        RunnerAction::Forward { device, port } => {
            let udid = resolve_device(&device)?;
            let Some(found) =
                smix_usbmux::find_by_serial(&udid).map_err(|e| CliError::Other(e.to_string()))?
            else {
                return Err(CliError::Other(format!(
                    "usbmux does not see device {udid}. It is the transport smix \
                     drives through, so its view is the one that counts — a device \
                     `devicectl` calls available can still be off the USB bus.\n\
                     Check the cable, then `smix sim list`."
                )));
            };
            let forward = smix_usbmux::forward(found.device_id, port, port)
                .map_err(|e| CliError::Other(format!("bind 127.0.0.1:{port}: {e}")))?;
            println!(
                "forwarding 127.0.0.1:{} -> {udid}:{port}",
                forward.local_port()
            );
            // Hold it open. The forwarder lives for as long as
            // this process does, which is the whole reason this
            // subcommand exists — a listener in the `runner up`
            // process would die with it.
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
        RunnerAction::Uninstall { platform, device } => {
            if platform != RunPlatform::Android {
                return Err(CliError::Other(
                    "runner uninstall is Android-only: the iOS runner is launched by \
                     xcodebuild and installs no standalone package"
                        .to_string(),
                ));
            }
            let serial = resolve_android_serial(&device)?;
            smix_capsule::runner_android::uninstall(&serial).map_err(CliError::Other)?;
        }
        RunnerAction::Down {
            platform,
            device_pos,
            device,
            include_unrecorded,
            take_over,
            runner_port,
        } => runner_down::run(
            platform,
            device_pos.or(device),
            include_unrecorded,
            take_over,
            runner_port,
        )?,
        RunnerAction::Cycle {
            platform,
            runner_project,
            runner_port: port_flag,
        } => {
            // The platform is a flag here, the same shape as
            // `down` and `up`, rather than a second notation
            // invented for this verb.
            //
            // It used to take neither platform nor device,
            // dispatch straight into the iOS path, and read
            // iOS's state.json — so typed against an Android
            // runner it went looking in another platform's
            // records, found nothing, and answered "no runner
            // recorded". A consumer reported that sentence as a
            // state problem, because that is what it reads as.
            // The verb had never worked there: `fn cycle` does
            // not exist in the Android runner at all.
            //
            // §9 #1 (iii): a capability that is not available is
            // a loud error, never a quiet wrong answer.
            if platform == RunPlatform::Android {
                return Err(CliError::Other(
                    "runner cycle has no Android path. Cycling restarts the \
                     xcodebuild test host, and the Android runner is an \
                     instrumentation with no counterpart to restart. Use \
                     `smix runner down --platform android --device <serial>` \
                     then `smix runner up --platform android --device \
                     <serial>`. Until 6.6 this read iOS's records and told \
                     you no runner was recorded."
                        .to_string(),
                ));
            }
            let port = act::runner_port(port_flag)?;
            smix_capsule::runner::cycle(&root, port, runner_project.as_deref())
                .map_err(CliError::Other)?;
        }
        RunnerAction::Supervise {
            runner_project,
            runner_port: port,
        } => {
            let port = act::runner_port(port)?;
            smix_capsule::runner::supervise(&root, port, runner_project.as_deref())
                .map_err(CliError::Other)?;
        }
        RunnerAction::Install { path, force } => {
            if let Some(target) = path {
                runner_install_into(&target, force)?;
            } else {
                runner_install_default(force)?;
            }
        }
        _ => unreachable!("cmd::runner routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(
    clippy::too_many_arguments,
    reason = "one parameter per flag of the command"
)]
pub(crate) async fn up(
    root: PathBuf,
    device: Option<String>,
    device_flag: Option<String>,
    platform: Option<RunPlatform>,
    bundle: Option<String>,
    runner_project: Option<PathBuf>,
    port_flag: Option<u16>,
    supervise: bool,
    team: Option<String>,
    no_launch: bool,
    force: bool,
    take_over: bool,
) -> Result<ExitCode, CliError> {
    // clap has refused neither and both
    let device = device
        .or(device_flag)
        .expect("clap requires one of the two forms");
    let platform =
        crate::platform::runner_up_platform(platform, lookup_registered(&device).map(|s| s.kind));
    if platform == RunPlatform::Android {
        reject_ios_only_up_flags(runner_project.is_some(), supervise).map_err(CliError::Other)?;
        let port = port_flag
            .or_else(|| lookup_registered(&device).and_then(|s| s.runner_port))
            .unwrap_or(smix_capsule::runner_android::DEFAULT_ANDROID_PORT);
        // The adb serial is the device id, but it still
        // has to be a device smix was invited to touch:
        // this installs an APK.
        let serial = resolve_android_serial(&device)?;
        let opts = smix_capsule::runner_android::UpOptions {
            timeout_secs: smix_capsule::runner::up_timeout_secs(
                smix_capsule::runner::ANDROID_UP_TIMEOUT_SECS,
            )
            .map_err(CliError::Other)?,
            force,
            take_over,
            app: bundle,
            relaunch: !no_launch,
        };
        smix_capsule::runner_android::up_with_options(&root, &serial, port, &opts)
            .map_err(CliError::Other)?;
        return Ok(std::process::ExitCode::SUCCESS);
    }
    // port: --runner-port / SMIX_RUNNER_PORT, the registered port, 22087
    let sims_port = lookup_registered(&device).and_then(|s| s.runner_port);
    let port = port_flag
        .or(sims_port)
        .unwrap_or(smix_runner_wire::DEFAULT_IOS_RUNNER_PORT);
    let udid = resolve_device(&device)?;
    // a physical device needs a signing team and another
    // destination; the registry says which, never the id's shape
    let physical_team = match lookup_registered(&device) {
        Some(sim) if sim.kind.is_physical() => {
            let facts = smix_capsule::signing::collect_facts(&udid);
            Some(
                smix_capsule::signing::resolve_team(team.as_deref(), &facts)
                    .map_err(|e| CliError::Other(e.to_string()))?,
            )
        }
        _ => None,
    };
    // Bare `smix runner up` defaults to record_enabled=false;
    // the capsule path (`capsule::up`) overrides to true
    // via TEST_RUNNER_SMIX_RECORD_ENABLED=1.
    let target = match physical_team.as_deref() {
        Some(team) => smix_capsule::runner::RunnerTarget::Physical { team },
        None => smix_capsule::runner::RunnerTarget::Simulator,
    };
    // Turn the simulator on here, and write down that we
    // did. It came up either way — `xcodebuild test
    // -destination platform=iOS Simulator,id=…` boots it
    // as a side effect — but then nothing on the machine
    // could say who turned it on, and `lease owner` exits
    // 3 for a device that is very much running. That code
    // is what `pick-dev-sim` reads, so a good simulator
    // looked busy and the 4.1.0 ship failed on it.
    //
    // §9 #9: who booted a device is a fact about the
    // machine. Letting a subprocess create that fact
    // without recording it is the same as not having it.
    if physical_team.is_none() {
        let simctl = SimctlClient::new();
        // the same room a `sim boot` needs; a device already up needs none
        budget::check_boot(&udid, 0).await.map_err(|e| {
            CliError::Other(format!(
                "{e}\n  or boot it first, waiting for room: smix sim boot {udid} --wait <seconds>"
            ))
        })?;
        let claim =
            boot_record::boot_and_record(&simctl, &udid, std::time::Duration::from_secs(120))
                .await
                .map_err(CliError::Other)?;
        if claim == BootClaim::ClaimAsOurs {
            settings_cmd::defaults::apply_at_boot(&simctl, &udid, &udid).await?;
        }
    }
    smix_capsule::runner::up_on(
        &root,
        &udid,
        port,
        bundle.as_deref(),
        runner_project.as_deref(),
        smix_capsule::runner::UpOptions {
            supervise,
            attach_without_relaunch: no_launch,
            force_recover: force,
            ..Default::default()
        },
        target,
    )
    .map_err(CliError::Other)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_runner_up_refuses_what_it_cannot_do() {
        assert!(reject_ios_only_up_flags(false, false).is_ok());

        for (project, supervise, expected) in [
            (true, false, "--runner-project"),
            (false, true, "--supervise"),
        ] {
            let err = reject_ios_only_up_flags(project, supervise)
                .expect_err("an iOS-only flag must be refused, not dropped");
            assert!(err.contains(expected), "{expected} unnamed in: {err}");
            assert!(
                err.contains("--bundle"),
                "the refusal must say what DOES work, and --bundle does now: {err}"
            );
        }
    }

    #[test]
    fn every_dropped_flag_is_named_at_once() {
        // One flag per run would make a user re-run twice to discover two
        // problems.
        let err = reject_ios_only_up_flags(true, true).expect_err("both are iOS-only");
        for flag in ["--runner-project", "--supervise"] {
            assert!(err.contains(flag), "{flag} unnamed in: {err}");
        }
        assert!(err.contains("they are"), "plural form expected in: {err}");
    }
}

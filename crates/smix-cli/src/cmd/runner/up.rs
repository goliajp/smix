//! `smix runner up`: which runner a device gets, and how it is built.

use super::built_as;
use super::read_back;
use crate::CliError;
use crate::device_ownership::BootClaim;
use crate::lookup_registered;
use crate::platform::RunPlatform;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::settings_cmd;
use smix_capsule::bring_up::{RunnerRequest, bring_up};
use smix_simctl::SimctlClient;
use smix_simctl::registry::{DeviceKind, RegisteredSim, runner_bundle_prefix_refusal};
use std::path::PathBuf;
use std::process::ExitCode;

/// The bundle id prefix a runner build was given, and who gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BundlePrefix {
    pub(crate) value: String,
    /// The alias whose registered value it is; `None` for the flag.
    pub(super) registered_for: Option<String>,
}

impl BundlePrefix {
    /// Who gave it.
    pub(super) fn from(&self) -> String {
        match &self.registered_for {
            Some(device) => format!("registered for {device}"),
            None => "--runner-bundle-prefix".to_string(),
        }
    }

    /// How a refusal names it: the flag and its value, or the value and
    /// the alias it is registered for.
    pub(super) fn named(&self) -> String {
        match &self.registered_for {
            Some(_) => format!("{} ({})", self.value, self.from()),
            None => format!("{} {}", self.from(), self.value),
        }
    }

    /// The line `runner up` prints before bring-up, which builds a runner
    /// only when none is serving the device.
    fn says(&self) -> String {
        format!(
            "a runner built by this command is signed as {p}.SmixRunner and \
             {p}.SmixRunnerUITests ({from})",
            p = self.value,
            from = self.from()
        )
    }
}

/// The prefix the runner for `device` is built under: the flag, else the
/// one `registered` for the device, else none, which keeps the project's
/// ids. Only a registered physical iPhone may have one; for anything else
/// a prefix from either place is refused, not dropped.
pub(crate) fn bundle_prefix_for(
    device: &str,
    flag: Option<&str>,
    row: Option<&RegisteredSim>,
    registered: Option<&str>,
    android: bool,
) -> Result<Option<BundlePrefix>, String> {
    let kind = match (android, row) {
        (true, _) => DeviceKind::Emulator,
        (false, Some(row)) => row.kind,
        (false, None) => DeviceKind::Simulator,
    };
    let Some(why) = runner_bundle_prefix_refusal(kind) else {
        return Ok(match (flag, registered) {
            (Some(said), _) => Some(BundlePrefix {
                value: said.to_string(),
                registered_for: None,
            }),
            (None, Some(recorded)) => Some(BundlePrefix {
                value: recorded.to_string(),
                registered_for: Some(device.to_string()),
            }),
            (None, None) => None,
        });
    };
    match (flag, registered, row) {
        (Some(_), _, Some(_)) => Err(format!(
            "{why} {device} is not registered as a physical iPhone: drop \
             --runner-bundle-prefix."
        )),
        (Some(_), _, None) => Err(format!(
            "{why} {device} is not a registered device, and smix takes an unregistered \
             one for a simulator: drop --runner-bundle-prefix, or register the iPhone \
             with `smix sim register <ALIAS> --device {device} --kind physical-ios`."
        )),
        (None, Some(recorded), _) => Err(format!(
            "{why} {device} is registered with runnerBundlePrefix {recorded}, which only \
             a physical iPhone may carry: register it again without \
             --runner-bundle-prefix."
        )),
        (None, None, _) => Ok(None),
    }
}

/// Refuse `runner up` flags that only the iOS path implements.
///
/// The Android branch reads `--runner-port` and nothing else. It used to
/// accept the other three silently: the app flag went nowhere (the Android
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
         --app (the app to leave in front), --no-launch, --force, --take-over.",
        offenders.join(" / "),
        if offenders.len() == 1 {
            "it is"
        } else {
            "they are"
        },
    ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "one parameter per flag of the command"
)]
pub(crate) async fn up(
    root: PathBuf,
    device: String,
    platform: Option<RunPlatform>,
    bundle: Option<String>,
    runner_project: Option<PathBuf>,
    port_flag: Option<u16>,
    supervise: bool,
    team: Option<String>,
    prefix_flag: Option<String>,
    no_launch: bool,
    force: bool,
    take_over: bool,
) -> Result<ExitCode, CliError> {
    let platform =
        crate::platform::runner_up_platform(platform, lookup_registered(&device).map(|s| s.kind));
    let row = lookup_registered(&device);
    // kept by the id of a registered device; an unregistered one has none
    let kept = row.as_ref().map_or(Ok(None), |row| {
        crate::stored_prefix::stored(row.kind, &row.udid)
    });
    let registered = match (kept, &prefix_flag) {
        (Ok(kept), _) => kept,
        // the flag is what this build uses: what is kept is not needed to go on
        (Err(unread), Some(said)) => {
            eprintln!(
                "runner up: {unread}\nrunner up: going on with --runner-bundle-prefix {said}"
            );
            None
        }
        (Err(unread), None) => return Err(CliError::Other(unread)),
    };
    let prefix = bundle_prefix_for(
        &device,
        prefix_flag.as_deref(),
        row.as_ref(),
        registered.as_deref(),
        platform == RunPlatform::Android,
    )
    .map_err(CliError::Other)?;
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
        bring_up(
            crate::host::host(),
            &root,
            &serial,
            port,
            RunnerRequest::Android(opts),
            |_| async { Ok(()) },
        )
        .await
        .map_err(CliError::Other)?;
        read_back::runner::runner_up(&serial, port).print();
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
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
    let physical = row.as_ref().is_some_and(|sim| sim.kind.is_physical());
    // a runner that is there is kept, or with --force cycled as it was
    // recorded: what this command was given is compared before either
    if physical
        && let Some(recorded) =
            built_as::of_the_runner_there(&leases, &udid).map_err(CliError::Other)?
    {
        built_as::serving(
            &device,
            physical,
            recorded.as_ref(),
            team.as_deref(),
            prefix.as_ref(),
        )
        .map_err(CliError::Other)?;
    }
    let build = smix_capsule::runner::build_for(
        &leases,
        &udid,
        smix_capsule::runner::BuildAsked::New {
            physical,
            team: team.as_deref(),
            bundle_prefix: prefix.as_ref().map(|p| p.value.as_str()),
        },
    )
    .map_err(CliError::Other)?;
    // Bare `smix runner up` defaults to record_enabled=false;
    // the capsule path (`capsule::up`) overrides to true
    // via TEST_RUNNER_SMIX_RECORD_ENABLED=1.
    if let Some(prefix) = &prefix {
        println!("runner up: {}", prefix.says());
    }
    let request = RunnerRequest::Apple {
        target: build.target(),
        bundle: bundle.as_deref(),
        project: runner_project.as_deref(),
        options: smix_capsule::runner::UpOptions {
            supervise,
            attach_without_relaunch: no_launch,
            force_recover: force,
            ..Default::default()
        },
    };
    bring_up(crate::host::host(), &root, &udid, port, request, |claim| {
        let udid = &udid;
        async move {
            if claim == BootClaim::ClaimAsOurs {
                settings_cmd::defaults::apply_at_boot(&SimctlClient::new(), udid, udid)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    })
    .await
    .map_err(CliError::Other)?;
    let recorded = if physical {
        smix_capsule::runner::signed_as(&leases, &udid).map_err(CliError::Other)?
    } else {
        None
    };
    let said = built_as::serving(
        &device,
        physical,
        recorded.as_ref(),
        team.as_deref(),
        prefix.as_ref(),
    )
    .map_err(CliError::Other)?;
    if let Some(note) = &said.note {
        println!("runner up: {note}");
    }
    read_back::runner::runner_up(&udid, port)
        .with(&crate::outcome::fields!({ "runnerBundlePrefix": said.prefix }))
        .print();
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: DeviceKind) -> RegisteredSim {
        RegisteredSim {
            device_name: "fixture".into(),
            kind,
            destructive_opt_in: false,
            udid: "00000000-0000000000000C11".into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
        }
    }

    #[test]
    fn the_flag_wins_over_the_registered_prefix_and_none_keeps_the_project_s() {
        let phone = row(DeviceKind::PhysicalIos);
        let kept = Some("com.example.recorded");
        let said = bundle_prefix_for("phone", Some("com.example.said"), Some(&phone), kept, false)
            .unwrap()
            .unwrap();
        assert_eq!(said.value, "com.example.said");
        assert!(
            said.says().ends_with("(--runner-bundle-prefix)"),
            "{}",
            said.says()
        );

        let recorded = bundle_prefix_for("phone", None, Some(&phone), kept, false)
            .unwrap()
            .unwrap();
        assert_eq!(recorded.value, "com.example.recorded");
        assert_eq!(
            recorded.says(),
            "a runner built by this command is signed as com.example.recorded.SmixRunner \
             and com.example.recorded.SmixRunnerUITests (registered for phone)"
        );

        assert_eq!(
            bundle_prefix_for("phone", None, Some(&phone), None, false),
            Ok(None)
        );
    }

    #[test]
    fn a_prefix_for_anything_but_a_physical_iphone_is_refused_by_name() {
        let mut refused = 0;
        for kind in DeviceKind::ALL {
            if kind == DeviceKind::PhysicalIos {
                continue;
            }
            let android = matches!(kind, DeviceKind::Emulator | DeviceKind::PhysicalAndroid);
            let plain = row(kind);
            let said = Some("com.example.said");
            let why = bundle_prefix_for("dev", said, Some(&plain), None, android)
                .expect_err("the flag is refused");
            assert!(why.contains("--runner-bundle-prefix applies to a physical iPhone only"));
            assert!(
                why.contains("dev is not registered as a physical iPhone"),
                "{why}"
            );

            let kept = Some("com.example.recorded");
            let why = bundle_prefix_for("dev", None, Some(&plain), kept, android)
                .expect_err("a registered one is refused too");
            assert!(
                why.contains("runnerBundlePrefix com.example.recorded"),
                "{why}"
            );

            assert_eq!(
                bundle_prefix_for("dev", None, Some(&plain), None, android),
                Ok(None)
            );
            refused += 1;
        }
        assert_eq!(refused, 3);

        let why = bundle_prefix_for("SOME-ID", Some("com.example.said"), None, None, false)
            .expect_err("an unregistered device is taken for a simulator");
        assert!(
            why.contains("simulator's runner is built unsigned"),
            "{why}"
        );
        assert!(why.contains("--kind physical-ios"), "{why}");
        assert_eq!(
            bundle_prefix_for("SOME-ID", None, None, None, false),
            Ok(None)
        );
    }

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
                err.contains("--app"),
                "the refusal must say what does work: {err}"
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
